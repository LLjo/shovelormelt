//! Snowpack simulation: what the snow on the ground is like, hour by hour.
//!
//! Pure and physics-lite. The pack is a stack of [`Layer`]s, each with frozen mass, liquid
//! water, refrozen ice and a thickness. Every hour [`Pack::step`] adds new snow
//! (Hedström–Pomeroy density) or glaze from freezing rain, melts from the top with an
//! energy-balance-lite model (sun, air temperature and wind, rain heat), drains and pools the
//! meltwater, refreezes liquid when the surface loses heat (wet snow turns to crust and ice),
//! and settles the layers. The equations, constants and sources are in `docs/engine.md`.

mod layer;
#[cfg(test)]
mod tests;

pub use layer::*;

/// Water equivalent of 1 cm of Open-Meteo snowfall: "7 cm of snow = 10 mm of water".
pub const SWE_PER_SNOWFALL_CM: f64 = 10.0 / 7.0;
/// Energy to melt 1 kg of ice at 0 °C.
pub const LATENT_HEAT_FUSION_J_KG: f64 = 334_000.0;
/// Heat capacity of rain water.
pub const WATER_HEAT_J_KG_K: f64 = 4_180.0;

/// Turbulent heat exchange in calm air (free convection), per °C of air temperature.
pub const SENSIBLE_CALM_W_M2_K: f64 = 5.0;
/// Extra turbulent exchange per m/s of wind (bulk transfer, C_H ≈ 0.0015).
pub const SENSIBLE_PER_WIND_W_M2_K: f64 = 2.0;
/// Incoming longwave grows by about 4σT³ per °C of air temperature near 0 °C.
pub const LONGWAVE_W_M2_K: f64 = 4.6;
/// Wind assumed when the forecast has none, m/s.
pub const DEFAULT_WIND_MS: f64 = 3.0;

/// Albedo of new snow (FSM).
pub const ALBEDO_FRESH: f64 = 0.85;
/// Albedo of old, melting snow (FSM).
pub const ALBEDO_MIN: f64 = 0.5;
/// Snowfall that fully refreshes the albedo (FSM).
pub const ALBEDO_REFRESH_KG_M2: f64 = 10.0;
/// Albedo decay time scale for cold snow (FSM).
pub const ALBEDO_DECAY_COLD_H: f64 = 1000.0;
/// Albedo decay time scale for melting snow (FSM).
pub const ALBEDO_DECAY_MELT_H: f64 = 100.0;

/// Settling: frozen density relaxes towards this in cold, dry snow (FSM)...
pub const MAX_DENSITY_COLD_KG_M3: f64 = 300.0;
/// ...and towards this in wet or melting snow (FSM).
pub const MAX_DENSITY_WET_KG_M3: f64 = 500.0;
/// Settling time scale (FSM).
pub const SETTLING_H: f64 = 200.0;

/// New snow merges into the top layer when their densities are this close.
pub const MERGE_DENSITY_KG_M3: f64 = 30.0;
/// A layer must hold this share of the pack's mass to set the pack's condition.
pub const CONDITION_MIN_SHARE: f64 = 0.2;
/// Layers kept apart; more are merged with their most similar neighbour.
pub const MAX_LAYERS: usize = 8;
/// A layer with less frozen mass than this, in kg/m², is gone.
const TRACE_KG_M2: f64 = 0.01;

// exp(-1 h / time scale); `f64::exp` is not const. A test checks them.
const SETTLE_KEEP: f64 = 0.995_012_479_192_682_4;
const ALBEDO_KEEP_COLD: f64 = 0.999_000_499_833_375;
const ALBEDO_KEEP_MELT: f64 = 0.990_049_833_749_168_1;

/// Weather for one hour, as the simulation needs it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HourWeather {
    pub temperature_c: f64,
    /// Snowfall water equivalent, kg/m² (1 kg/m² = 1 mm of water).
    pub snowfall_kg_m2: f64,
    pub rain_mm: f64,
    pub shortwave_wm2: f64,
    pub wind_ms: f64,
}

/// Snow melted during one hour, credited to the heat sources in proportion, in kg/m².
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeltDrivers {
    pub sun_kg_m2: f64,
    pub warmth_kg_m2: f64,
    pub rain_kg_m2: f64,
}

impl MeltDrivers {
    pub fn total(&self) -> f64 {
        self.sun_kg_m2 + self.warmth_kg_m2 + self.rain_kg_m2
    }

    pub fn add(&mut self, other: &MeltDrivers) {
        self.sun_kg_m2 += other.sun_kg_m2;
        self.warmth_kg_m2 += other.warmth_kg_m2;
        self.rain_kg_m2 += other.rain_kg_m2;
    }
}

/// What happened during one [`Pack::step`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepReport {
    /// Snow depth lost to melting (not to settling).
    pub melt_cm: f64,
    pub melted: MeltDrivers,
    /// Liquid water that froze.
    pub refrozen_kg_m2: f64,
}

/// The snow on the ground: layers from the pavement up, and the surface albedo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pack {
    layers: [Layer; MAX_LAYERS],
    len: usize,
    albedo: f64,
}

impl Default for Pack {
    fn default() -> Self {
        Pack::EMPTY
    }
}

impl Pack {
    pub const EMPTY: Pack = Pack {
        layers: [Layer::EMPTY; MAX_LAYERS],
        len: 0,
        albedo: ALBEDO_FRESH,
    };

    /// A pack of one layer.
    pub fn of(layer: Layer) -> Pack {
        let mut pack = Pack::EMPTY;
        pack.push(layer);
        pack
    }

    /// Bottom first.
    pub fn layers(&self) -> &[Layer] {
        &self.layers[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn depth_cm(&self) -> f64 {
        // Folding from +0.0: an empty sum of f64 is -0.0.
        self.layers().iter().fold(0.0, |d, l| d + l.thickness_m) * 100.0
    }

    /// Snow water equivalent: the weight on the ground, kg/m².
    pub fn swe_kg_m2(&self) -> f64 {
        self.layers().iter().fold(0.0, |m, l| m + l.mass_kg_m2())
    }

    pub fn albedo(&self) -> f64 {
        self.albedo
    }

    /// The hardest condition that makes up a fair share of the pack's mass.
    pub fn condition(&self) -> Option<Condition> {
        let total = self.swe_kg_m2();
        let mut by_condition = [0.0; Condition::ALL.len()];
        for l in self.layers() {
            by_condition[l.condition() as usize] += l.mass_kg_m2();
        }
        Condition::ALL
            .into_iter()
            .rev()
            .find(|&c| total > 0.0 && by_condition[c as usize] >= CONDITION_MIN_SHARE * total)
    }

    /// Mass-weighted stickiness, 0..1.
    pub fn stickiness(&self) -> f64 {
        let total = self.swe_kg_m2();
        if total <= 0.0 {
            return 0.0;
        }
        self.layers()
            .iter()
            .map(|l| l.stickiness() * l.mass_kg_m2())
            .sum::<f64>()
            / total
    }

    /// Scales the pack to `depth_cm`, keeping its densities and fractions. An empty pack
    /// becomes settled old snow.
    pub fn scale_to_depth(&mut self, depth_cm: f64) {
        let current = self.depth_cm();
        if depth_cm <= 0.0 {
            *self = Pack::EMPTY;
        } else if current <= 0.0 {
            *self = Pack::of(Layer::old_snow(depth_cm));
        } else {
            let f = depth_cm / current;
            self.layers[..self.len].iter_mut().for_each(|l| l.scale(f));
        }
    }

    /// Advances the pack by one hour of `w`.
    pub fn step(&mut self, w: &HourWeather) -> StepReport {
        let mut report = StepReport::default();
        let t = w.temperature_c;
        let freezing = t < 0.0;
        let glaze = if freezing { w.rain_mm.max(0.0) } else { 0.0 };
        let snow = w.snowfall_kg_m2.max(0.0);
        if self.is_empty() {
            if snow <= 0.0 && glaze <= 0.0 {
                return report;
            }
            self.albedo = ALBEDO_FRESH;
        }

        // Precipitation. Rain on a freezing surface glazes it with ice.
        if glaze > 0.0 {
            match self.top_mut() {
                Some(top) if top.refrozen_fraction() >= ICE_REFROZEN => {
                    top.absorb(&Layer::glaze(glaze))
                }
                _ => self.push(Layer::glaze(glaze)),
            }
        }
        if snow > 0.0 {
            let fresh = Layer::new_snow(snow, t);
            match self.top_mut() {
                Some(top) if mergeable(top, &fresh) => top.absorb(&fresh),
                _ => self.push(fresh),
            }
            self.albedo += (ALBEDO_FRESH - self.albedo) * (snow / ALBEDO_REFRESH_KG_M2).min(1.0);
        }

        // Energy balance at the surface, W/m².
        let exchange =
            SENSIBLE_CALM_W_M2_K + SENSIBLE_PER_WIND_W_M2_K * w.wind_ms.max(0.0) + LONGWAVE_W_M2_K;
        let sun = (1.0 - self.albedo) * w.shortwave_wm2.max(0.0);
        let air = exchange * t;
        let rain_heat = if freezing {
            0.0
        } else {
            w.rain_mm.max(0.0) * WATER_HEAT_J_KG_K * t / 3600.0
        };
        let net = sun + air + rain_heat;
        let kg_per_wm2 = 3600.0 / LATENT_HEAT_FUSION_J_KG;

        if net > 0.0 {
            let melted = self.melt(net * kg_per_wm2, &mut report.melt_cm);
            let heat = sun + air.max(0.0) + rain_heat;
            if heat > 0.0 {
                report.melted = MeltDrivers {
                    sun_kg_m2: melted * sun / heat,
                    warmth_kg_m2: melted * air.max(0.0) / heat,
                    rain_kg_m2: melted * rain_heat / heat,
                };
            }
        } else if net < 0.0 {
            report.refrozen_kg_m2 = self.refreeze(-net * kg_per_wm2);
        }

        if !freezing && w.rain_mm > 0.0 {
            if let Some(top) = self.top_mut() {
                top.liquid_kg_m2 += w.rain_mm;
            }
        }
        self.drain();
        self.drop_empty_layers();
        self.settle(t >= 0.0);

        if snow <= 0.0 {
            let keep = if net > 0.0 && t >= 0.0 {
                ALBEDO_KEEP_MELT
            } else {
                ALBEDO_KEEP_COLD
            };
            self.albedo = ALBEDO_MIN + (self.albedo - ALBEDO_MIN) * keep;
        }
        report
    }

    fn push(&mut self, layer: Layer) {
        if self.len == MAX_LAYERS {
            self.merge_most_similar();
        }
        self.layers[self.len] = layer;
        self.len += 1;
    }

    fn top_mut(&mut self) -> Option<&mut Layer> {
        self.len.checked_sub(1).map(|i| &mut self.layers[i])
    }

    /// Merges the adjacent pair of layers that differ least.
    fn merge_most_similar(&mut self) {
        let i = (0..self.len - 1)
            .min_by(|&i, &j| {
                let di = self.layers[i].distance(&self.layers[i + 1]);
                let dj = self.layers[j].distance(&self.layers[j + 1]);
                di.total_cmp(&dj)
            })
            .expect("merging needs two layers");
        let upper = self.layers[i + 1];
        self.layers[i].absorb(&upper);
        self.layers.copy_within(i + 2..self.len, i + 1);
        self.len -= 1;
    }

    /// Drops layers with no frozen mass left; their water goes to the layer below.
    fn drop_empty_layers(&mut self) {
        let mut kept = 0;
        for i in 0..self.len {
            let l = self.layers[i];
            if l.frozen_kg_m2 > TRACE_KG_M2 {
                self.layers[kept] = l;
                kept += 1;
            } else if kept > 0 {
                self.layers[kept - 1].liquid_kg_m2 += l.liquid_kg_m2;
            }
        }
        self.len = kept;
    }

    /// Melts up to `kg` from the top down. Returns what melted.
    fn melt(&mut self, mut kg: f64, melt_cm: &mut f64) -> f64 {
        let mut melted = 0.0;
        for l in self.layers[..self.len].iter_mut().rev() {
            if kg <= 0.0 {
                break;
            }
            let m = kg.min(l.frozen_kg_m2);
            if m <= 0.0 {
                continue;
            }
            let share = m / l.frozen_kg_m2;
            *melt_cm += l.thickness_m * share * 100.0;
            l.thickness_m *= 1.0 - share;
            l.refrozen_kg_m2 *= 1.0 - share;
            l.frozen_kg_m2 -= m;
            l.liquid_kg_m2 += m;
            kg -= m;
            melted += m;
        }
        melted
    }

    /// Freezes up to `kg` of liquid water from the top down. Returns what froze.
    fn refreeze(&mut self, mut kg: f64) -> f64 {
        let mut frozen = 0.0;
        for l in self.layers[..self.len].iter_mut().rev() {
            if kg <= 0.0 {
                break;
            }
            let f = kg.min(l.liquid_kg_m2);
            l.liquid_kg_m2 -= f;
            l.frozen_kg_m2 += f;
            l.refrozen_kg_m2 += f;
            kg -= f;
            frozen += f;
        }
        frozen
    }

    /// Lets water beyond each layer's capacity drain down. The bottom layer pools some on the
    /// pavement; the rest runs off.
    fn drain(&mut self) {
        let mut carried = 0.0;
        for i in (0..self.len).rev() {
            let l = &mut self.layers[i];
            l.liquid_kg_m2 += carried;
            carried = (l.liquid_kg_m2 - l.capacity_kg_m2(i == 0)).max(0.0);
            l.liquid_kg_m2 -= carried;
        }
    }

    /// Settles each layer: its frozen density relaxes towards the maximum for cold or wet
    /// snow (FSM's compaction option 0).
    fn settle(&mut self, warm: bool) {
        for l in &mut self.layers[..self.len] {
            let target = if warm || l.liquid_kg_m2 > 0.0 {
                MAX_DENSITY_WET_KG_M3
            } else {
                MAX_DENSITY_COLD_KG_M3
            };
            let rho = l.frozen_density_kg_m3();
            if rho < target {
                l.thickness_m = l.frozen_kg_m2 / (target - (target - rho) * SETTLE_KEEP);
            }
        }
    }
}

/// Whether new snow joins the top layer instead of starting its own: both dry, no crust,
/// similar density.
fn mergeable(top: &Layer, fresh: &Layer) -> bool {
    top.liquid_kg_m2 <= 0.0
        && top.refrozen_fraction() < CRUST_REFROZEN
        && (top.frozen_density_kg_m3() - fresh.frozen_density_kg_m3()).abs() <= MERGE_DENSITY_KG_M3
}
