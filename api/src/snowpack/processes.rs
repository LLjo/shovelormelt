//! The physical processes inside the pack, one hour at a time: melting, refreezing, drainage
//! and settling. [`Pack::step`](super::Pack::step) runs them in order.

use super::{
    Pack, MAX_DENSITY_COLD_KG_M3, MAX_DENSITY_WET_KG_M3, MAX_LAYERS, POND_KG_M2, SETTLE_KEEP,
    TRACE_KG_M2,
};

impl Pack {
    /// Drops layers with no frozen mass left; their water goes to the layer below.
    pub(super) fn drop_empty_layers(&mut self) {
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
    pub(super) fn melt(&mut self, mut kg: f64, melt_cm: &mut f64) -> f64 {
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
    pub(super) fn refreeze(&mut self, mut kg: f64) -> f64 {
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

    /// Lets water beyond each layer's capacity drain down. Up to [`POND_KG_M2`] pools on the
    /// pavement, in the pores from the bottom up: on top of a glaze, or of a sliver too thin
    /// to hold it. The rest runs off.
    pub(super) fn drain(&mut self) {
        let mut pool = [0.0; MAX_LAYERS];
        let mut left = POND_KG_M2;
        for (share, l) in pool.iter_mut().zip(self.layers()) {
            *share = left.min(l.pool_room_kg_m2());
            left -= *share;
        }
        let mut carried = 0.0;
        for i in (0..self.len).rev() {
            let l = &mut self.layers[i];
            l.liquid_kg_m2 += carried;
            carried = (l.liquid_kg_m2 - l.capacity_kg_m2(pool[i])).max(0.0);
            l.liquid_kg_m2 -= carried;
        }
    }

    /// Settles each layer: its frozen density relaxes towards the maximum for cold or wet
    /// snow (FSM's compaction option 0).
    pub(super) fn settle(&mut self, warm: bool) {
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
