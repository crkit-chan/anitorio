use std::collections::{HashMap, HashSet};

use glam::{DVec2, IVec2, dvec2, ivec2};

use super::prelude::*;
use crate::prelude::*;

/// Tracks cells occupied by power poles.
#[derive(Default)]
pub struct PowerPoleOccupied {
    coverage:     f64,
    half_bounds:  DVec2,
    has_coverage: bool,
    ref_entity:   BlueprintEntity,
    /// Requests store a packed (i32, i32) as a u64
    requests:     HashSet<u64, foldhash::fast::FixedState>,
    start_pos:    DVec2,
}
impl PowerPoleOccupied {
    pub fn new(mut start_pos: DVec2, args: &BlueprintArgs) -> Result<Self, JsError> {
        let quality = args.power_pole_quality.clone();
        let name = args.power_pole_name.as_ref();
        let name = name.map_or(constants::DEFAULT_POWER_POLE_NAME, |v| v.as_ref());

        let data = super::data::with_prototype_data(|data| {
            let p = data.electric_poles.iter().find(|p| *p.name == *name);
            let p = p.ok_or_else(|| js_err!("No power pole with name '{name}'!"))?;
            Ok::<_, JsError>(p.clone())
        })?;
        let bounding_box = dvec2(f64::from(data.tile_width), f64::from(data.tile_height));
        let dists = &data.supply_area_distances;
        let half_cov = dists.iter().find(|d| quality == Some(d.quality.clone()));
        let cov = 2.0 * half_cov.unwrap_or(&dists[0]).supply_area_distance;
        let ref_sig = SignalID::intern_with_quality("entity", name, quality.as_deref())?;

        start_pos += bounding_box * const { dvec2(-0.5, 0.5) };

        Ok(Self {
            coverage: if args.include_power_poles { cov } else { 0.0 },
            half_bounds: bounding_box / 2.0,
            has_coverage: args.include_power_poles,
            ref_entity: BlueprintEntity::new_from_signal(0, ref_sig, start_pos),
            start_pos,
            ..Default::default()
        })
    }

    /// Generates power pole entities and wires for powering the blueprint.
    ///
    /// # Arguments
    ///
    /// * `base_ent_n` - Starting entity number.
    /// * `args` - Args for generating the blueprint.
    ///
    /// # Returns
    ///
    /// A tuple with power pole entities, their wires, occupied grid cells, and
    /// the next entity number.
    pub fn generate_power_poles(
        &mut self, base_ent_n: u32, args: &BlueprintArgs,
    ) -> (Vec<BlueprintEntity>, Wires, u32) {
        let mut poles: Vec<BlueprintEntity> = Vec::new();
        let mut wires = Wires::new();
        let mut curr_ent_n = base_ent_n;
        let cov = self.coverage;
        if cov == 0.0 {
            return (Vec::new(), wires, base_ent_n);
        }

        let horiz = args.prefer_horizontal_wires ^ args.image_args.rotate.swaps_dimensions();
        let mut pole_pos_map = HashMap::<u64, u32>::new();
        let n_poles = self.requests.len();
        let requests: Vec<_> = std::mem::take(&mut self.requests).into_iter().collect();
        let mut requests: Vec<IVec2> = bytemuck::cast_vec(requests);
        requests.sort_unstable_by(|&a, &b| a.y.cmp(&b.y).then_with(|| a.x.cmp(&b.x)));

        for (i, &req) in requests.iter().enumerate() {
            if matches!(args.image_args.mode, Mode::Static { .. }) && i.rem_euclid(100) == 0 {
                set_progress(
                    0.70,
                    0.85,
                    (i + 1) as f64 / n_poles as f64,
                    &format!("Preparing power poles ({} / {n_poles})...", i + 1),
                );
            }
            pole_pos_map.insert(bytemuck::cast(req), curr_ent_n);
            curr_ent_n += 1;
        }

        let offset_below = ivec2(0, cov as i32);
        let offset_left = ivec2(-cov as i32, 0);

        for (i, (&pos, &ent_n)) in pole_pos_map.iter().enumerate() {
            if std::hint::unlikely(
                matches!(args.image_args.mode, Mode::Static { .. }) && i.rem_euclid(100) == 0,
            ) {
                set_progress(
                    0.85,
                    0.90,
                    (i + 1) as f64 / n_poles as f64,
                    &format!("Generating power poles ({} / {n_poles})...", i + 1),
                );
            }

            let mut en = self.ref_entity.clone();
            let pos: IVec2 = bytemuck::cast(pos);

            if (horiz || !pole_pos_map.contains_key(&bytemuck::cast(pos + offset_below)))
                && let Some(&prev) = pole_pos_map.get(&bytemuck::cast(pos + offset_left))
            {
                wires.push([prev, WIRE_C, ent_n, WIRE_C]);
            }
            if (!horiz || !pole_pos_map.contains_key(&bytemuck::cast(pos + offset_left)))
                && let Some(&prev) = pole_pos_map.get(&bytemuck::cast(pos + offset_below))
            {
                wires.push([prev, WIRE_C, ent_n, WIRE_C]);
            }

            en.entity_number = ent_n;
            en.position += pos.as_dvec2();
            poles.push(en);
        }

        (poles, wires, curr_ent_n)
    }

    /// Tests if it is possible to place an entity at the given point, without
    /// overlapping with a power pole.
    ///
    /// # Returns
    ///
    /// A `bool` indicating whether the power pole would NOT occupy the given
    /// point.
    #[inline]
    #[must_use]
    pub fn test(&self, mut point: DVec2) -> bool {
        point -= self.start_pos;

        let center = (point / self.coverage).round() * self.coverage;
        let delta = (point - center).abs();

        delta.x >= self.half_bounds.x || delta.y >= self.half_bounds.y
    }

    #[inline]
    #[must_use]
    fn test_center(&self, mut point: DVec2) -> (bool, DVec2) {
        if !self.has_coverage {
            return (true, DVec2::ZERO);
        }

        point -= self.start_pos;

        let center = (point / self.coverage).round() * self.coverage;
        let delta = (point - center).abs();
        let did_hit = delta.x >= self.half_bounds.x || delta.y >= self.half_bounds.y;

        (did_hit, center)
    }

    /// Requests that a power pole be placed to power the given point.
    ///
    /// # Returns
    ///
    /// A `bool` indicating whether the power pole would NOT occupy the given
    /// point.
    #[inline]
    pub fn request(&mut self, point: DVec2) -> bool {
        let (hit, center) = self.test_center(point);
        self.requests.insert(bytemuck::cast(center.as_ivec2()));
        hit
    }
}
