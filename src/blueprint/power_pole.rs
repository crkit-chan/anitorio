use indexmap::IndexMap;

use super::prelude::*;
use crate::hash::U64Hasher;
use crate::prelude::*;

/// Tracks cells occupied by power poles.
#[derive(Default)]
pub struct PowerPoleOccupied {
    coverage:    f64,
    half_bounds: DVec2,
    ref_entity:  BlueprintEntity,
    /// Requests store a packed (i32, i32) as a u64
    requests:    HashSet<u64, U64Hasher>,
    start_pos:   DVec2,
}
impl PowerPoleOccupied {
    pub fn new(args: &BlueprintArgs) -> Result<Option<Self>, JsError> {
        if !args.include_power_poles {
            return Ok(None);
        }

        let name = args.power_pole_name.as_deref().unwrap_or(DEFAULT_POWER_POLE_NAME);
        let quality = args.power_pole_quality.as_deref();
        let data = super::data::with_prototype_data(|data| {
            let p = data.electric_poles.iter().find(|p| *p.name == *name);
            let p = p.ok_or_else(|| js_err!("No power pole with name '{name}'!"))?;
            Ok::<_, JsError>(p.clone())
        })?;
        let half_bounds = ivec2(data.tile_width, data.tile_height).as_dvec2() / 2.0;
        let mut start_pos = dvec2(-1.0, 1.0) * half_bounds;
        start_pos.y -= f64::from(args.display_margin_y);

        Ok(Some(Self {
            coverage: (quality.and_then(|q| {
                let dists = &data.supply_area_distances;
                dists.iter().find(|d| d.quality.as_ref() == q).or_else(|| dists.first())
            }))
            .map_or_default(|v| 2.0 * v.supply_area_distance),
            ref_entity: BlueprintEntity::new_from_signal(
                0,
                SignalID::intern_with_quality("entity", name, quality)?,
                start_pos,
            ),
            half_bounds,
            start_pos,
            ..Default::default()
        }))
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
    pub fn into_power_poles(
        self, base_ent_n: u32, args: &BlueprintArgs,
    ) -> Result<(Box<[BlueprintEntity]>, Wires, u32), JsError> {
        let n_poles = self.requests.len();
        let mut poles = Vec::<BlueprintEntity>::with_capacity(n_poles);
        let mut wires = Wires::new();
        let mut curr_ent_n = base_ent_n;
        let cov = self.coverage;

        let horiz = args.prefer_horizontal_wires ^ args.image_args.rotate.swaps_dimensions();
        let pole_pos_map: IndexMap<u64, u32, U64Hasher> = {
            let mut reqs: Vec<u64> = self.requests.into_iter().collect();
            reqs.sort_unstable_by_key(|&packed| {
                let pos: IVec2 = bytemuck::cast(packed);
                (pos.y, pos.x)
            });
            (reqs.into_iter().enumerate().map(|(i, req)| {
                if matches!(args.image_args.mode, Mode::Static { .. }) && i.is_multiple_of(256) {
                    set_progress(
                        0.70,
                        0.85,
                        i as f64 / n_poles as f64,
                        format!("Preparing power poles ({} / {n_poles})...", i + 1),
                    )?;
                }
                Ok((bytemuck::cast(req), curr_ent_n + i as u32))
            }))
            .collect::<Result<_, JsError>>()? // Note: `indexmap` automatically reserves capacity using the iterator's size_hint()
        };
        curr_ent_n += pole_pos_map.len() as u32;

        let offset_below = ivec2(0, cov as i32);
        let offset_left = ivec2(-cov as i32, 0);

        for (i, (&pos, &ent_n)) in pole_pos_map.iter().enumerate() {
            if matches!(args.image_args.mode, Mode::Static { .. }) && i.is_multiple_of(256) {
                set_progress(
                    0.85,
                    0.90,
                    (i + 1) as f64 / n_poles as f64,
                    format!("Generating power poles ({} / {n_poles})...", i + 1),
                )?;
            }

            let mut en = self.ref_entity.clone();
            let pos: IVec2 = bytemuck::cast(pos);

            if (horiz || !pole_pos_map.contains_key(&bytemuck::cast::<_, u64>(pos + offset_below)))
                && let Some(&prev) = pole_pos_map.get(&bytemuck::cast::<_, u64>(pos + offset_left))
            {
                wires.push([prev, WIRE_C, ent_n, WIRE_C]);
            }
            if (!horiz || !pole_pos_map.contains_key(&bytemuck::cast::<_, u64>(pos + offset_left)))
                && let Some(&prev) = pole_pos_map.get(&bytemuck::cast::<_, u64>(pos + offset_below))
            {
                wires.push([prev, WIRE_C, ent_n, WIRE_C]);
            }

            en.entity_number = ent_n;
            en.position += pos.as_dvec2();
            poles.push(en);
        }

        Ok((poles.into_boxed_slice(), wires, curr_ent_n))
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
