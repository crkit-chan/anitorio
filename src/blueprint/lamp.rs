use super::power_pole::PowerPoleOccupied;
use super::prelude::*;
use crate::prelude::*;

pub struct GenerateLampsOutput {
    pub lamps:       Vec<BlueprintLampEntity>,
    pub metadata:    ObjectGeneratorMetadata,
    pub out_ent_ids: (Option<u32>, Option<u32>),
}

/// Generates a grid of lamp entities for the blueprint.
///
/// # Arguments
///
/// * `signals` - Signals to assign to each lamp.
/// * `grid_dim` - Number of lamps horizontally and vertically.
/// * `curr_frame` - Current frame.
/// * `occupied` - Tracks cells occupied by power poles.
/// * `base_ent_n` - Starting entity number for lamps.
/// * `start_pos` - Starting X and Y coordinates.
/// * `args` - Args for generating the blueprint.
///
/// # Returns
///
/// A tuple with lamp entities, lamp wires, the next entity number, and the
/// top-right lamp entity.
#[crate::perf("")]
pub fn generate_lamps(
    signal_data: &SignalData, grid_dim: UVec2, curr_frame: Option<RC<image::DynamicImage>>,
    mut occupied: Option<&mut PowerPoleOccupied>, base_ent_n: u32, start_pos: DVec2,
    args: &BlueprintArgs,
) -> Result<GenerateLampsOutput, JsError> {
    let mut ents: Vec<BlueprintLampEntity> = Vec::new();
    let mut wires = Wires::new();
    let mut top_left_ent_n: Option<u32> = None;
    let mut top_right_ent_n: Option<u32> = None;
    let grayscale_bits = args.image_args.grayscale_bits;

    // Auto-rotate wires based on image rotation
    let prefer_horizontal_wires =
        args.prefer_horizontal_wires ^ args.image_args.rotate.swaps_dimensions();
    let base_pos = start_pos + const { dvec2(0.5, 0.5) }; // Lamps are centered on the middle of a tile
    let mode = args.image_args.mode;
    let get_ent_num = |r: u32, c: u32| -> u32 { base_ent_n + r * grid_dim.x + c };
    let mut prev_ent_ns: Vec<Option<u32>> = vec![None; grid_dim.x as usize];
    let curr_frame = curr_frame.as_ref().map(|f| f.to_rgba8());

    for r in 0..grid_dim.y as usize {
        let mut prev_ent_n: Option<u32> = None; // Used for horizontal wires
        let mut did_connect_row = false; // Track whether we've connected a row yet
        let mut was_top = false;

        for c in (0..grid_dim.x as usize).rev() {
            let pos = base_pos + dvec2(c as f64, r as f64);

            if !occupied.as_deref_mut().is_none_or(|o| o.request(pos)) {
                continue;
            }

            let curr_ent_n = get_ent_num(r as u32, c as u32);
            let index = r * grid_dim.x as usize + c;
            let lamp = BlueprintLampEntity {
                entity_number: curr_ent_n,
                mode:          if matches!(args.image_args.mode, Mode::Static { combs: false, .. })
                {
                    BlueprintLampEntityMode::Static
                } else if grayscale_bits > 0 {
                    BlueprintLampEntityMode::Mode1
                } else {
                    BlueprintLampEntityMode::Mode2
                },
                position:      pos,
                json_bytes:    if matches!(args.image_args.mode, Mode::Static { combs: false, .. })
                {
                    let frame = curr_frame.as_ref();
                    let frame =
                        frame.ok_or_js_err("StaticImage without combinators requires a frame")?;
                    let p = frame.get_pixel(c as u32, r as u32);
                    let [r, g, b, ..] = p.0;

                    Color::serialize_rgb8_to_json_bytes([r, g, b]).into_boxed_slice()
                } else {
                    signal_data[index].json.as_bytes().into()
                },
            };

            if core::hint::unlikely(top_right_ent_n.is_none()) {
                top_right_ent_n = Some(curr_ent_n); // Handle case of only one column
            }

            if !matches!(mode, Mode::Static { combs: false, .. }) {
                let is_top = core::hint::unlikely(prev_ent_ns[c].is_none());

                // prev_ents_n tracks the entity numbers for the rows above
                // if it's none then we never connected the top row
                if !matches!(mode, Mode::LampGrid | Mode::Static { timer: false, .. })
                    && (is_top && (r == 0 || core::hint::unlikely(top_left_ent_n.is_none())))
                    && let Some(prev) = prev_ent_n
                {
                    wires.push([curr_ent_n, WIRE_R, prev, WIRE_R]); // horizontal timing wire
                }
                if (is_top || prefer_horizontal_wires || core::hint::unlikely(was_top))
                    && let Some(prev) = prev_ent_n
                {
                    wires.push([curr_ent_n, WIRE_G, prev, WIRE_G]); // horizontal data wire
                }
                if (!did_connect_row || !prefer_horizontal_wires)
                    && let Some(prev) = prev_ent_ns[c]
                {
                    wires.push([curr_ent_n, WIRE_G, prev, WIRE_G]); // vertical data wire
                    did_connect_row = true;
                }
                was_top = is_top;
            }

            ents.push(lamp);
            prev_ent_n = Some(curr_ent_n);
            prev_ent_ns[c] = prev_ent_n;
        }

        if core::hint::unlikely(top_left_ent_n.is_none()) {
            top_left_ent_n = prev_ent_n;
        }
    }

    Ok(GenerateLampsOutput {
        lamps:       ents,
        metadata:    ObjectGeneratorMetadata {
            wires,
            next_ent_n: get_ent_num(grid_dim.y - 1, grid_dim.x - 1) + 1,
        },
        out_ent_ids: (top_left_ent_n, top_right_ent_n),
    })
}
