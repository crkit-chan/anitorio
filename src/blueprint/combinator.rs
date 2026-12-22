use core::cell::RefCell;

use super::power_pole::PowerPoleOccupied;
use super::prelude::*;
use crate::hash::U64Hasher;
use crate::palette::ColorPalettePixelSlice;
use crate::prelude::*;
use crate::{arithmetic_conds, decider_cond, mkwires};

/// Tracks the combinator position data.
///
/// This is used for optimal layout packing based on the max group size. E.g. for group size 1, all
/// combinators are laid out vertically. For larger group sizes, prefers horizontal layouts where
/// possible.
///
/// This is loaded in from JS once. In the future this allows support for user-defined combinator
/// position data.
///
/// Combinators use their [`BlueprintEntity::player_description()`] property to identify
/// combinators. This also contains the wires for the combinators.
#[thread_local]
static COMB_POS_DATA: RefCell<Vec<CombinatorPositionData>> = RefCell::default();

/// Representation of a combinator or other blueprint entity from the output of
/// [`generate_combinators()`].
pub enum BlueprintCombinatorEntity {
    /// Specialised decider combinator entity serialisation struct. This bypasses the
    /// [`BlueprintEntity`] JSON serialisation, and has methods for super-fast optimised direct JSON
    /// bytes serialisation.
    DeciderCombinator(BlueprintDeciderCombinatorEntity),
    /// Other entity, that defers to [`BlueprintEntity`].
    Other(BlueprintEntity),
}

/// An entry of position data for the combinators.
#[derive(serde::Serialize, Clone)]
struct CombinatorPositionData {
    /// The compression mode this entry represents. E.g. for [`Delta`][`SignalCompression::Delta`]
    /// compression, this [`CombinatorPositionData`] is expected to contain delta combinators.
    compression:    Option<SignalCompression>,
    /// The dimensions the position data represents
    dim:            DVec2,
    /// A list of [`ImageArgs::grayscale_bits`] entries this data is valid for
    grayscale_bits: Box<[u32]>,
    /// The blueprint data containing the combinators + wires.
    blueprint:      Blueprint,
}

/// Gets the bounding box of the combinator (the range of space it takes up).
#[inline]
pub fn get_bounding_box(en: &BlueprintEntity) -> Result<core::ops::Range<DVec2>, JsError> {
    // Map the entity name to a known bounding box
    let half_offset = match en.name().as_ref() {
        ARI_CB | DEC_CB => match en.direction() {
            None | Some(DIR_U | DIR_D) => const { dvec2(1.0, 2.0) },
            Some(DIR_L | DIR_R) => const { dvec2(2.0, 1.0) },
            _ => err_js!("Unsupported entity direction"),
        },
        CONSTANT_CB => const { dvec2(1.0, 1.0) },
        v => err_js!("Unsupported entity type '{v}'"),
    } / 2.0;

    // Bounds is from the middle of the entity to half its offset both ways
    Ok((en.position - half_offset)..(en.position + half_offset))
}

/// Loads the JSON combinator data. Called from JS.
pub fn load_comb_pos_json<R: io::Read>(data_json_reader: R) -> Result<(), JsError> {
    #[derive(serde::Deserialize)]
    struct CombinatorPositionJson {
        compression: Option<SignalCompression>,
        bits:        OneOrMany<u32>,
        blueprints:  OneOrMany<PositionEntry>,
    }
    #[derive(Clone, serde::Deserialize)]
    struct PositionEntry {
        blueprint: String,
    }

    let parsed: Box<[CombinatorPositionJson]> = serde_json::from_reader(data_json_reader)?;
    let data_iter = parsed.into_iter().flat_map(|cb| {
        cb.blueprints.into_iter().map(move |entry| {
            let mut blueprint = Blueprint::from_blueprint(entry.blueprint)?;
            let mut bounds = DVec2::INFINITY..DVec2::NEG_INFINITY;

            // Extend bounds to fit all entities
            for en in &blueprint.blueprint.entities {
                let core::ops::Range { start, end } = get_bounding_box(en)?;
                bounds.start = bounds.start.min(start);
                bounds.end = bounds.end.max(end);
            }

            // Apply offsets
            for en in &mut blueprint.blueprint.entities {
                en.position -= bounds.start;
            }

            Ok(CombinatorPositionData {
                blueprint,
                compression: cb.compression,
                dim: bounds.end - bounds.start,
                grayscale_bits: cb.bits.as_ref().into(),
            })
        })
    });

    // Cache the results
    COMB_POS_DATA.replace(data_iter.collect::<Result<_, JsError>>()?);

    Ok(())
}

/// Wrapper struct around output from [`generate_combinators()`]
pub struct GenerateCombinatorsOutput {
    pub data_cbs:   LazyCombinators,
    pub other_ents: Vec<BlueprintEntity>,
    pub metadata:   ObjectGeneratorMetadata,

    pub in_ent_n:  u32,
    pub out_ent_n: u32,
}

/// Generates combinator entities and wiring for each frame group.
///
/// # Arguments
///
/// * `ticks_per_group` - Ticks per group.
/// * `occupied` - Tracks cells occupied by power poles.
/// * `base_ent_n` - Starting entity number.
/// * `start_pos` - Starting X and Y coordinates.
/// * `max_cols_per_grp` - Maximum columns per group. Used to detect if compact layout should be
///   used.
/// * `args` Blueprint arguments.
///
/// # Returns
///
/// [`GenerateCombinatorsOutput`] (containing data comb entities), and
/// (``other_entities``, first connection entity, target output entity).
///
/// Does not populate combinators with data.
#[crate::perf("")]
pub fn generate_combinators(
    base_ent_n: u32, start_pos: DVec2, max_cols_per_grp: u32, args: &BlueprintArgs,
    mut occupied: Option<&mut PowerPoleOccupied>, palette_colors: Option<&ColorPalettePixelSlice>,
) -> Result<GenerateCombinatorsOutput, JsError> {
    // Positions for combinators, for different widths.
    // TODO: Don't recalculate this for every group
    let mut pos_map = HashMap::<String, BlueprintEntity>::new();
    let use_vertical_layout = max_cols_per_grp < 2;
    let use_delta_comp = args.signal_compression == Some(SignalCompression::Delta);
    let use_const_cbs = matches!(args.image_args.mode, Mode::Static { const_cb: true, .. });
    let bits = args.image_args.bits(); // Number of grayscale / palette bits

    let cb_midpoint = if use_const_cbs {
        const { dvec2(0.5, -0.5) }
    } else if use_vertical_layout {
        const { dvec2(0.5, -1.0) } // Base position for vertical layout
    } else {
        const { dvec2(1.0, -0.5) } // Base position for horizontal layout
    };

    let mut in_ent_n: Option<u32> = None;
    let mut curr_ent_n = base_ent_n;
    let mut other_ents: Vec<BlueprintEntity> = Vec::new(); // shifters / etc
    let mut wires = Wires::new();
    let mut out_ent_n: Option<u32> = None;
    let mut palette_cb_height_diff: f64 = 0.0;
    let mut palette_in_ent_n: Option<u32> = None;
    let mut ent_to_palette_ent_n: Option<u32> = None;

    let mut data_cbs = LazyCombinators {
        base_pos: start_pos,
        cb_midpoint,
        direction: if use_const_cbs {
            DIR_D
        } else if use_vertical_layout {
            DIR_U
        } else {
            DIR_R
        },
        first_ent_n: (curr_ent_n == base_ent_n).then_some(curr_ent_n),
        // Calculate the offsets to test for collisions. In Factorio, all collision boxes are
        // rectangular.
        hitbox_offsets: {
            let size = cb_midpoint.abs() * 2.0;
            let dx = (0..size.x as usize).map(|v| v as f64 + 0.5 - size.x / 2.0);
            let dy = (0..size.y as usize).map(|v| v as f64 + 0.5 - size.y / 2.0);
            let dy = dy.collect::<Box<_>>();
            let deltas = dx.flat_map(|x| dy.iter().map(move |&y| dvec2(x, y)));
            deltas.collect::<Box<_>>()
        },
        in_ent_n: curr_ent_n,
        max_cols_per_grp,
        prev_ents_n: vec![None; max_cols_per_grp as usize].into_boxed_slice(),
        prev_prev_ents_n: vec![None; max_cols_per_grp as usize].into_boxed_slice(),
        target_name: (if use_const_cbs { CONSTANT_CB } else { DEC_CB }).to_owned(),
        ..Default::default()
    };

    if let Some(palette_colors) = palette_colors {
        struct EntityCand {
            grid_x: i32,
            ent_n:  u32,
        }

        let mut best_first_connection_cand: Option<EntityCand> = None;
        let prev_target_name = data_cbs.target_name.clone();
        DEC_CB.clone_into(&mut data_cbs.target_name);

        for (i, &color) in palette_colors.iter().enumerate().skip(1) {
            in_ent_n.get_or_insert(curr_ent_n); // The input timing wire should connect to the first palette combinator
            out_ent_n.get_or_insert(curr_ent_n);

            // Generate next entity without including wires
            let (next_ent_n, BlueprintCombinatorEntity::Other(mut en)) =
                data_cbs.next_entity(curr_ent_n, occupied.as_deref_mut(), true, true)
            else {
                err_js!("Expected BlueprintCombinatorEntity::Other from data_cbs.next_entity()");
            };
            let grid_x = data_cbs.grid_pos.x;

            en = en.with_control_behavior(ControlBehavior::decider(DeciderCombinatorParameters {
                conditions: boxed_slice![
                    decider_cond!(&VIRTUAL_EACH, ==, i32::from(i as u16))
                        .with_first_signal_networks("g"),
                ],
                outputs:    boxed_slice![DeciderCombinatorOutput::new(
                    &VIRTUAL_EACH,
                    Some(color.cast_signed()),
                )],
            }));

            if args.detailed_descriptions {
                let color_norm = color.to_be(); // Convert to big endian to format as RRGGBBAA
                let alpha = color_norm as u8;
                let color_str = if alpha == 255 {
                    format!("{:06X}", color_norm >> 8) // Convert RRGGBBAA to RRGGBB
                } else {
                    format!("{color_norm:08X}")
                };
                let description_parts = [
                    // Note: not i + 1 because we already skip the first colour (black)
                    format!(
                        "[font=var]Index combinator {i} / {}.",
                        palette_colors.len() - 1
                    ),
                    format!("\n'{i}' -> [color=#{color_str}]■[/color] #{color_str}.[/font]"),
                ];
                en = en.with_player_description(description_parts.join("\n"));
            }
            other_ents.push(en);

            if best_first_connection_cand.as_ref().is_none_or(|c| grid_x <= c.grid_x) {
                best_first_connection_cand = Some(EntityCand { grid_x, ent_n: curr_ent_n });
            }

            curr_ent_n = next_ent_n;
        }

        // Offset the height by the size of the generated palette combinators
        palette_cb_height_diff = f64::mul_add(
            (2.0 * f64::from(1 + data_cbs.grid_pos.y)),
            -cb_midpoint.y,
            palette_cb_height_diff,
        );

        data_cbs.reset();
        data_cbs.grid_pos.x = 0;
        data_cbs.grid_pos.y = 0;
        data_cbs.target_name = prev_target_name;

        if let Some(cand) = best_first_connection_cand {
            palette_in_ent_n = Some(cand.ent_n);
            data_cbs.out_ent_n = Some(cand.ent_n); // Maybe overridden by delta / grayscale
        }
    }

    // Find the most suitable combinator position data
    if let Some(best_pos_data) = {
        let data = COMB_POS_DATA.borrow();
        let filtered = data.iter().filter(|d| {
            // Look for a dim that supports the current max col size or smaller
            // + ensure compression and grayscale parameters match
            d.dim.x <= f64::from(max_cols_per_grp)
                && use_delta_comp == matches!(d.compression, Some(SignalCompression::Delta))
                && d.grayscale_bits.contains(&bits)
        });

        // We want the entry with the highest col support without overflowing
        filtered.max_by(|a, b| a.dim.x.total_cmp(&b.dim.x)).cloned()
    } {
        for en in best_pos_data.blueprint.blueprint.entities {
            if let Some(tag) = en.player_description() {
                pos_map.insert(tag.to_owned(), en);
            }
        }
    }

    if let Some(occupied) = occupied
        && false
    {
        const SEARCH_RADIUS: i32 = 10;

        #[inline]
        fn hitbox_mids(min: DVec2, max: DVec2) -> impl Iterator<Item = DVec2> {
            let (min, max) = (min.as_ivec2(), max.as_ivec2());
            (min.y..max.y).flat_map(move |y| {
                (min.x..max.x).map(move |x| ivec2(x, y).as_dvec2() + DVec2::splat(0.5))
            })
        }

        let placement_origin = start_pos
            - dvec2(0.0, {
                let bounds = DVec2::INFINITY..DVec2::NEG_INFINITY;
                let bounds = pos_map.values().try_fold(bounds, |bounds, en| {
                    Ok::<_, JsError>(bounds.expanded(&get_bounding_box(en)?))
                })?;
                (bounds.end - bounds.start).y + palette_cb_height_diff
            });

        // Find the used entities so we can jiggle around the positions until they fit
        // in between the power poles
        let mut used_tags = Vec::new();

        if use_delta_comp {
            used_tags.extend(["delay", "memory"]);
        }
        if bits > 0 {
            used_tags.extend([">>", "AND"]);

            if palette_colors.is_none() && matches!(bits, 1 | 4) {
                used_tags.push("*");
            }
        }

        let used_tags: Vec<String> = (used_tags.into_iter().map(|tag| {
            ensure!(pos_map.contains_key(tag), "No '{tag}'! ({bits} bits)");
            Ok(tag.to_owned())
        }))
        .collect::<Result<_, JsError>>()?;

        let orig_positions: Vec<_> =
            used_tags.iter().map(|tag| (tag, pos_map[tag].position)).collect();

        // The leftmost boundary of the original combinator group.
        let orig_bounds =
            used_tags.iter().try_fold(f64::INFINITY..f64::NEG_INFINITY, |bounds, tag| {
                let core::ops::Range { start, end } = bounds;
                let bounds = get_bounding_box(&pos_map[tag])?;
                Ok::<_, JsError>(start.min(bounds.start.x)..end.max(bounds.end.x))
            })?;

        let fits = |offset: DVec2| -> Result<bool, JsError> {
            // Never shift the group further left than its original bounding box.
            if offset.x < 0.0 {
                return Ok(false);
            }

            used_tags.iter().try_fold(true, |_, tag| {
                let bounds = get_bounding_box(&pos_map[tag])?;
                let mut midpoints = hitbox_mids(bounds.start + offset, bounds.end + offset);
                Ok(midpoints.all(|pos| occupied.test(placement_origin + pos)))
            })
        };

        // Individual placement fallback.
        let mut placed = HashSet::<u64, U64Hasher>::default();

        for &(tag, orig_pos) in &orig_positions {
            let en = &pos_map[tag];
            let bounds = get_bounding_box(en)?;
            let new_positions = (-SEARCH_RADIUS..=SEARCH_RADIUS).flat_map(|y| {
                (-SEARCH_RADIUS..=SEARCH_RADIUS).map(move |x| orig_pos + ivec2(x, y).as_dvec2())
            });
            let new_positions = new_positions.filter(|&pos| {
                let offset = pos - orig_pos;

                // Do not allow any combinator to extend left of the original group boundary.
                let new_bounds = bounds.start.x + offset.x..bounds.end.x + offset.x;

                // Keep every combinator within the original group's horizontal bounds.
                if new_bounds.start < orig_bounds.start || new_bounds.end > orig_bounds.end {
                    return false;
                }

                hitbox_mids(bounds.start + offset, bounds.end + offset).all(|p| {
                    let tile = ivec2(p.x.floor() as i32, p.y.floor() as i32);
                    occupied.test(placement_origin + p)
                        && !placed.contains::<u64>(&bytemuck::cast(tile))
                })
            });
            let new_pos = new_positions.min_by(|a, b| {
                a.distance_squared(orig_pos).total_cmp(&b.distance_squared(orig_pos))
            });

            if let Some(new_pos) = new_pos {
                let offset = new_pos - orig_pos;
                let new_bounds = get_bounding_box(en)?;

                for p in hitbox_mids(new_bounds.start + offset, new_bounds.end + offset) {
                    placed.insert(bytemuck::cast(ivec2(p.x as i32, p.y as i32)));
                }

                (pos_map.get_mut(tag))
                    .ok_or_else(|| js_err!("No entry for tag '{tag}'"))?
                    .position = new_pos;
            } else {
                // No valid position found for this combinator.
                // Handle this case rather than silently accepting an overlap.
                log!("NO PLACE FOUND FOR");
            }
        }
    }

    let height = if pos_map.is_empty() {
        0.0
    } else {
        let mut bounds = DVec2::INFINITY..DVec2::NEG_INFINITY;

        // Extend bounds to fit all entities
        for en in pos_map.values() {
            bounds.expand(&get_bounding_box(en)?);
        }

        (bounds.end - bounds.start).y
    } + palette_cb_height_diff;

    // Finds the position for the combinator with the given tag, based off the
    // blueprint string we decoded earlier
    let get_pos = |tag: &str| pos_map[tag].position + start_pos - dvec2(0.0, height);
    let get_dir = |tag: &str| pos_map[tag].direction().unwrap_or_default();

    // Note: signal compression is auto-disabled if generating a static image
    if use_delta_comp {
        {
            let mut en = BlueprintEntity::new(curr_ent_n, DEC_CB, get_pos("delay"));
            en = en.with_custom_tag("delay comb").with_direction(get_dir("delay"));
            en.set_control_behavior(ControlBehavior::decider(DeciderCombinatorParameters {
                conditions: boxed_slice![decider_cond!(&VIRTUAL_EACH, !=, 0)],
                outputs:    boxed_slice![DeciderCombinatorOutput::new(&VIRTUAL_EACH, None)],
            }));
            if args.detailed_descriptions {
                en.set_player_description("Utility 1-tick delay combinator.");
            }
            other_ents.push(en);

            if let Some(palette_in_ent_n) = palette_in_ent_n {
                wires.push([palette_in_ent_n, WIRE_R, curr_ent_n, WIRE_R]);
            }
            in_ent_n.get_or_insert(curr_ent_n);
            data_cbs.in_ent_n = curr_ent_n; // Data combinator timing wires should share the same timing wires as this combinator
            curr_ent_n += 1;
        };
        {
            let mut en = BlueprintEntity::new(curr_ent_n, DEC_CB, get_pos("memory"));
            en = en.with_direction(get_dir("memory")).with_custom_tag("memory comb");
            en.set_control_behavior(ControlBehavior::decider(DeciderCombinatorParameters {
                conditions: boxed_slice![
                    decider_cond!(&VIRTUAL_EACH, !=, 0).with_first_signal_networks("g"),
                    decider_cond!(RC::clone(&args.timing_signals["p"]), !=, 0)
                        .with_first_signal_networks("r")
                        .with_compare_type("&"),
                ],
                outputs:    boxed_slice![
                    DeciderCombinatorOutput::new(&VIRTUAL_EACH, None).with_networks("g")
                ],
            }));
            if args.detailed_descriptions {
                en.set_player_description(
                    "Memory cell for delta compression. This holds all the signal values, then \
                     allows us to set any signal value by applying a delta. We can reach any \
                     number in one tick using overflow logic.",
                );
            }
            other_ents.push(en);
            data_cbs.out_ent_n = Some(curr_ent_n); // data combinators should output to the memory combinator

            ent_to_palette_ent_n = Some(curr_ent_n);

            // Self connection for memory
            wires.push([curr_ent_n, WIRE_G, curr_ent_n, WIRE_OUT_G]);
            wires.push(mkwires!(R other_ents; OUT "delay comb" => IN "memory comb"));
            curr_ent_n += 1;
        };
    }

    if bits > 0 {
        {
            let is_static_const_cb =
                matches!(args.image_args.mode, Mode::Static { const_cb: true, .. });
            let mut en = BlueprintEntity::new(curr_ent_n, ARI_CB, get_pos(">>"));
            en = en.with_custom_tag(">> comb").with_direction(get_dir(">>"));
            if args.detailed_descriptions {
                en.set_player_description(
                    "Shifts the input numbers until they are in the range of the current frame.",
                );
            }
            other_ents.push(en.with_control_behavior(ControlBehavior::arithmetic(
                ArithmeticCombinatorParameters {
                    first_signal:           Some((&VIRTUAL_EACH).into()),
                    // If we're generating a static image and using constant combinators,
                    // use the same output wire colour for input
                    first_signal_networks:  if is_static_const_cb { "r" } else { "g" }.into(),
                    second_signal:          Some(args.timing_signals["f"].clone()),
                    second_signal_networks: "r".into(),
                    second_constant:        0,
                    operation:              ArithmeticCombinatorParameterOperation::Shr,
                    output_signal:          Some((&VIRTUAL_EACH).into()),
                },
            )));

            data_cbs.out_ent_n = Some(curr_ent_n);
            in_ent_n.get_or_insert(curr_ent_n);
            curr_ent_n += 1;
        };
        {
            let mut en = BlueprintEntity::new(curr_ent_n, ARI_CB, get_pos("AND"));
            en = en.with_custom_tag("AND comb").with_direction(get_dir("AND"));
            if args.detailed_descriptions {
                en.set_player_description(
                    "Filters out the bits that are not relevant for the current frame, after \
                     bit-shifting. (The value of each signal encodes multiple frames)",
                );
            }
            other_ents.push(en.with_control_behavior(ControlBehavior::arithmetic(
                arithmetic_conds!(VIRTUAL_EACH, AND, ((1_u32 << bits) - 1).cast_signed() => VIRTUAL_EACH),
            )));

            ent_to_palette_ent_n = Some(curr_ent_n);
            if use_delta_comp {
                wires.push(mkwires!(G other_ents; OUT "memory comb" => IN ">> comb"));
                wires.push(mkwires!(R other_ents; OUT "delay comb" => IN ">> comb"));
            }
            wires.push(mkwires!(G other_ents; OUT ">> comb" => IN "AND comb"));
            curr_ent_n += 1;
        };

        if palette_colors.is_none() && matches!(bits, 1 | 4) {
            let mut en = BlueprintEntity::new(curr_ent_n, ARI_CB, get_pos("*"));
            en = en.with_custom_tag("* comb").with_direction(get_dir("*"));
            other_ents.push(en.with_control_behavior(ControlBehavior::arithmetic(
                arithmetic_conds!(VIRTUAL_EACH, *, if bits == 1 { 255 } else { 17 } => VIRTUAL_EACH),
            )));
            wires.push(mkwires!(G other_ents; OUT "AND comb" => IN "* comb"));
            curr_ent_n += 1;
        }
    }

    if let Some((a, b)) = palette_in_ent_n.zip(ent_to_palette_ent_n) {
        wires.push([a, WIRE_G, b, WIRE_OUT_G]);
    }

    let in_ent_n = in_ent_n.unwrap_or(curr_ent_n);
    let out_ent_n = out_ent_n.unwrap_or_else(|| (curr_ent_n - 1).max(base_ent_n));

    data_cbs.base_pos.y -= height;
    data_cbs.first_ent_n = (curr_ent_n == base_ent_n).then_some(curr_ent_n);

    Ok(GenerateCombinatorsOutput {
        data_cbs,
        in_ent_n,
        out_ent_n,
        other_ents,
        metadata: ObjectGeneratorMetadata {
            wires,
            next_ent_n: curr_ent_n + u32::from(curr_ent_n == base_ent_n),
        },
    })
}

/// Temporary object that can be used to incrementally generate combinators (without having to do
/// them all beforehand)
#[derive(Default)]
pub struct LazyCombinators {
    base_pos:         DVec2,
    cb_midpoint:      DVec2,
    curr_pos:         DVec2,
    direction:        u8,
    /// Forces the first entity number for e.g. when ``LazyCombinators.next()``
    /// returns the first entity a wire should connect to
    first_ent_n:      Option<u32>,
    grid_pos:         IVec2,
    hitbox_offsets:   Box<[DVec2]>,
    max_cols_per_grp: u32,
    offset:           DVec2,
    out_ent_n:        Option<u32>,
    prev_ents_n:      Box<[Option<u32>]>,
    prev_prev_ents_n: Box<[Option<u32>]>,
    target_name:      String,
    tick_i:           usize,
    in_ent_n:         u32,
    pub wires:        Wires,
}
impl LazyCombinators {
    #[inline]
    pub fn next(
        &mut self, curr_ent_n: u32, occupied: Option<&mut PowerPoleOccupied>,
    ) -> (u32, BlueprintCombinatorEntity) {
        self.next_entity(curr_ent_n, occupied, false, false)
    }

    #[inline]
    fn next_entity(
        &mut self, mut curr_ent_n: u32, occupied: Option<&mut PowerPoleOccupied>,
        connect_inputs: bool, force_other: bool,
    ) -> (u32, BlueprintCombinatorEntity) {
        if let Some(ent_n) = self.first_ent_n {
            curr_ent_n = ent_n; // Forcibly use a custom ent_n for wiring if first
        }

        let (mut curr_pos, mut offset): (DVec2, DVec2);
        let (cb_mid, mut grid_pos) = (self.cb_midpoint, self.grid_pos);

        loop {
            offset = cb_mid * (1 + 2 * grid_pos).as_dvec2(); // Set target midpoint
            curr_pos = self.base_pos + offset;

            if offset.x + self.cb_midpoint.x > f64::from(self.max_cols_per_grp) {
                grid_pos.x = 0;
                grid_pos.y += 1;
            } else if occupied.as_ref().is_some_and(|occupied| {
                self.hitbox_offsets.iter().any(|o| !occupied.test(curr_pos + *o))
            }) {
                grid_pos.x += 1; // Note we test if powerage is needed, don't necessarily request it
            } else {
                break;
            }
        }

        if self.tick_i == 0 {
            if let Some(data_in_ent_n) = self.out_ent_n {
                self.wires.push([data_in_ent_n, WIRE_G, curr_ent_n, WIRE_OUT_G]);
            }
            self.wires.push([self.in_ent_n, WIRE_R, curr_ent_n, WIRE_R]);
        }

        let x_i = grid_pos.x as usize;
        {
            let prefer_horiz = false;
            let mut cands = Vec::<usize>::new();

            if grid_pos.y > 0 && (!prefer_horiz || grid_pos.x == 0) {
                cands.push(x_i); // Vertical connection
            }
            if grid_pos.x > 0
                && (prefer_horiz
                    || self.prev_ents_n[x_i].is_none()
                    || self.prev_prev_ents_n[x_i - 1].is_none())
            {
                cands.push(x_i - 1); // Horizontal connection
            }
            for i in cands {
                if let Some(prev) = self.prev_ents_n[i] {
                    self.wires.push([prev, WIRE_R, curr_ent_n, WIRE_R]); // Timing signals wire
                    self.wires.push([prev, WIRE_OUT_G, curr_ent_n, WIRE_OUT_G]); // Lamp data wire

                    if connect_inputs {
                        self.wires.push([prev, WIRE_G, curr_ent_n, WIRE_G]); // Lamp data wire
                    }
                }
            }
        }

        grid_pos.x += 1;

        self.curr_pos = curr_pos;
        self.grid_pos = grid_pos;
        self.offset = offset;
        self.prev_ents_n[x_i] = Some(curr_ent_n);
        self.prev_prev_ents_n[x_i] = self.prev_ents_n[x_i];
        self.tick_i += 1;

        let en = if !force_other && self.target_name == DEC_CB {
            BlueprintCombinatorEntity::DeciderCombinator(BlueprintDeciderCombinatorEntity {
                entity_number: curr_ent_n,
                direction: self.direction,
                position: self.curr_pos,
                ..Default::default()
            })
        } else {
            let en = BlueprintEntity::new(curr_ent_n, &self.target_name, self.curr_pos)
                .with_direction(self.direction);
            BlueprintCombinatorEntity::Other(en)
        };

        self.first_ent_n.take(); // Discard ``first_ent_n`
        occupied.map(|v| v.request(curr_pos));

        (curr_ent_n + 1, en)
    }

    fn reset(&mut self) {
        self.tick_i = 0;
        self.prev_ents_n.fill(None);
        self.prev_prev_ents_n.fill(None);
    }
}
