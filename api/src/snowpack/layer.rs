//! One layer of the snowpack, and the snow condition it is in.

use serde::Serialize;

/// Density of ice.
pub const ICE_DENSITY_KG_M3: f64 = 917.0;
/// Density given to snow that was on the ground before the simulation started.
pub const OLD_SNOW_DENSITY_KG_M3: f64 = 250.0;

/// Liquid water a layer holds, as a share of its frozen mass (HBV's CWH).
pub const HOLDING_CAPACITY: f64 = 0.1;
/// Extra water the bottom layer holds because pavement does not drain: slush.
pub const POND_KG_M2: f64 = 3.0;

/// Refrozen share at which a layer counts as crust...
pub const CRUST_REFROZEN: f64 = 0.03;
/// ...and as ice: refrozen slush gets here.
pub const ICE_REFROZEN: f64 = 0.25;
/// Liquid share (by mass) at which a layer counts as wet...
pub const WET_LIQUID: f64 = 0.02;
/// ...and as slush.
pub const SLUSH_LIQUID: f64 = 0.15;

/// What the snow is like: its hardness and cohesion class, from soft to hard to shovel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Dry snow.
    Powder,
    /// Moist to wet snow: heavy and sticky.
    Wet,
    /// Soaked snow with water pooling in it.
    Slush,
    /// Melt-freeze crust: wet snow that refroze.
    Crust,
    /// Mostly refrozen water: ice.
    Ice,
}

impl Condition {
    /// Softest first.
    pub const ALL: [Condition; 5] = [
        Condition::Powder,
        Condition::Wet,
        Condition::Slush,
        Condition::Crust,
        Condition::Ice,
    ];

    /// How the condition reads in a sentence: "while it is still powder".
    pub fn noun(self) -> &'static str {
        match self {
            Condition::Powder => "powder",
            Condition::Wet => "wet snow",
            Condition::Slush => "slush",
            Condition::Crust => "crust",
            Condition::Ice => "ice",
        }
    }
}

/// Density of new snow: Hedström & Pomeroy (1998) up to 0 °C, then rising linearly as wet
/// flakes fall, capped at 200 kg/m³.
pub fn new_snow_density(temperature_c: f64) -> f64 {
    if temperature_c <= 0.0 {
        67.92 + 51.25 * (temperature_c / 2.59).exp()
    } else {
        (119.17 + 20.0 * temperature_c).min(200.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Layer {
    /// Snow grains and ice, kg/m².
    pub frozen_kg_m2: f64,
    /// The part of `frozen_kg_m2` that is meltwater or rain frozen in place.
    pub refrozen_kg_m2: f64,
    /// Liquid water held in the pores, kg/m².
    pub liquid_kg_m2: f64,
    pub thickness_m: f64,
}

impl Layer {
    pub const EMPTY: Layer = Layer {
        frozen_kg_m2: 0.0,
        refrozen_kg_m2: 0.0,
        liquid_kg_m2: 0.0,
        thickness_m: 0.0,
    };

    /// Fresh snow of `swe` kg/m² at the density for `temperature_c`.
    pub fn new_snow(swe: f64, temperature_c: f64) -> Layer {
        Layer {
            frozen_kg_m2: swe,
            thickness_m: swe / new_snow_density(temperature_c),
            ..Layer::EMPTY
        }
    }

    /// Settled, dry snow `depth_cm` deep.
    pub fn old_snow(depth_cm: f64) -> Layer {
        let thickness_m = depth_cm / 100.0;
        Layer {
            frozen_kg_m2: thickness_m * OLD_SNOW_DENSITY_KG_M3,
            thickness_m,
            ..Layer::EMPTY
        }
    }

    /// `kg` of rain frozen on contact: glaze ice.
    pub fn glaze(kg: f64) -> Layer {
        Layer {
            frozen_kg_m2: kg,
            refrozen_kg_m2: kg,
            liquid_kg_m2: 0.0,
            thickness_m: kg / ICE_DENSITY_KG_M3,
        }
    }

    /// Ice and water, kg/m²: the weight to move.
    pub fn mass_kg_m2(&self) -> f64 {
        self.frozen_kg_m2 + self.liquid_kg_m2
    }

    /// Bulk density, water included.
    pub fn density_kg_m3(&self) -> f64 {
        if self.thickness_m > 0.0 {
            self.mass_kg_m2() / self.thickness_m
        } else {
            ICE_DENSITY_KG_M3
        }
    }

    /// Density of the snow grains and ice alone.
    pub fn frozen_density_kg_m3(&self) -> f64 {
        if self.thickness_m > 0.0 {
            self.frozen_kg_m2 / self.thickness_m
        } else {
            ICE_DENSITY_KG_M3
        }
    }

    /// Share of the frozen mass that is refrozen water, 0..1.
    pub fn refrozen_fraction(&self) -> f64 {
        if self.frozen_kg_m2 > 0.0 {
            (self.refrozen_kg_m2 / self.frozen_kg_m2).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Share of the mass that is liquid, 0..1.
    pub fn liquid_fraction(&self) -> f64 {
        let mass = self.mass_kg_m2();
        if mass > 0.0 {
            self.liquid_kg_m2 / mass
        } else {
            0.0
        }
    }

    /// 0..1: how much the snow clings to a shovel. Dry snow slides off; moist snow (a few
    /// percent water, snowball weather) sticks most; soaked slush slops off again.
    pub fn stickiness(&self) -> f64 {
        let x = self.liquid_fraction();
        if x <= 0.03 {
            x / 0.03
        } else if x <= 0.10 {
            1.0
        } else {
            (1.0 - 0.5 * (x - 0.10) / 0.15).max(0.5)
        }
    }

    pub fn condition(&self) -> Condition {
        let refrozen = self.refrozen_fraction();
        let liquid = self.liquid_fraction();
        if refrozen >= ICE_REFROZEN {
            Condition::Ice
        } else if liquid >= SLUSH_LIQUID {
            Condition::Slush
        } else if refrozen >= CRUST_REFROZEN {
            Condition::Crust
        } else if liquid >= WET_LIQUID {
            Condition::Wet
        } else {
            Condition::Powder
        }
    }

    /// Water this layer holds before the rest drains to the layer below, `pool` of it pooled
    /// on the pavement. Never more than fits in the pores.
    pub fn capacity_kg_m2(&self, pool: f64) -> f64 {
        (HOLDING_CAPACITY * self.frozen_kg_m2 + pool).min(self.pores_kg_m2())
    }

    /// Room for a pool: the pores this layer's own water does not fill.
    pub fn pool_room_kg_m2(&self) -> f64 {
        (self.pores_kg_m2() - HOLDING_CAPACITY * self.frozen_kg_m2).max(0.0)
    }

    /// Water that fits in the pores, kg/m².
    fn pores_kg_m2(&self) -> f64 {
        (self.thickness_m - self.frozen_kg_m2 / ICE_DENSITY_KG_M3).max(0.0) * 1000.0
    }

    /// Adds `other` to this layer.
    pub fn absorb(&mut self, other: &Layer) {
        self.frozen_kg_m2 += other.frozen_kg_m2;
        self.refrozen_kg_m2 += other.refrozen_kg_m2;
        self.liquid_kg_m2 += other.liquid_kg_m2;
        self.thickness_m += other.thickness_m;
    }

    /// Multiplies every amount by `f`, keeping densities and fractions.
    pub fn scale(&mut self, f: f64) {
        self.frozen_kg_m2 *= f;
        self.refrozen_kg_m2 *= f;
        self.liquid_kg_m2 *= f;
        self.thickness_m *= f;
    }

    /// How different two layers are, for merging the most similar pair.
    pub fn distance(&self, other: &Layer) -> f64 {
        (self.frozen_density_kg_m3() - other.frozen_density_kg_m3()).abs() / 100.0
            + (self.liquid_fraction() - other.liquid_fraction()).abs() * 20.0
            + (self.refrozen_fraction() - other.refrozen_fraction()).abs() * 20.0
    }
}
