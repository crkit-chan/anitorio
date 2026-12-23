use core::cell::RefCell;

use indexmap::IndexSet;
use json_cursor::{Cursor, opts};

use super::prelude::*;
use crate::prelude::*;

const OPTS: u128 = opts::NO_CHECK | opts::NO_WHITESPACE;

pub type SignalData = Box<[SignalDataEntry]>;
pub struct SignalDataEntry {
    pub json:   Box<str>,
    pub signal: RC<SignalID>,
}

type FixedState = foldhash::fast::FixedState;
type InternedStrings = HashSet<RC<str>, FixedState>;
type SignalRepr = (RC<str>, RC<str>);

#[thread_local]
static SIGNAL_DATA: RefCell<Option<SignalDataCache>> = RefCell::new(None);

#[thread_local]
static PROTOTYPE_DATA: RefCell<PrototypeData> = RefCell::new(PrototypeData {
    blacklist_signals: HashSet::with_hasher(FixedState::with_seed(0)),
    electric_poles:    Vec::new(),
    signals:           IndexSet::with_hasher(FixedState::with_seed(0)),
});

struct SignalDataCache {
    prev_args:   SignalDataCacheArgs,
    signal_data: SignalData,
}

#[derive(Clone, Debug, Eq, PartialEq, tsify::Tsify, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalDataCacheArgs {
    mode:           Mode,
    signal_sorting: SignalSorting,
    timing_signals: TimingSignals,
}
impl From<&BlueprintArgs> for SignalDataCacheArgs {
    fn from(value: &BlueprintArgs) -> Self {
        Self {
            mode:           value.image_args.mode,
            signal_sorting: value.signal_sorting,
            timing_signals: value.timing_signals.clone(),
        }
    }
}

#[derive(Clone)]
pub struct ElectricPoleSupplyAreaDistancePrototypeData {
    pub quality:              RC<str>,
    pub supply_area_distance: f64,
}

#[derive(Clone)]
pub struct ElectricPolePrototypeData {
    pub name:                  RC<str>,
    pub supply_area_distances: Box<[ElectricPoleSupplyAreaDistancePrototypeData]>,
    pub tile_width:            i32,
    pub tile_height:           i32,
}

#[derive(Clone)]
pub struct PrototypeData {
    pub blacklist_signals: HashSet<RC<SignalID>, FixedState>,
    pub electric_poles:    Vec<ElectricPolePrototypeData>,
    pub signals:           IndexSet<RC<SignalID>, FixedState>,
}

const DEFAULT_SIGNALS: &[(&str, &[&str])] = &[
    ("entity", &[ARI_CB, CONSTANT_CB, DEC_CB, LAMP]),
    ("virtual", &[EACH]),
];

/// Interns a string, returning the existing allocation when possible.
#[inline]
fn intern(value: &str, strings: &mut InternedStrings) -> RC<str> {
    #[allow(clippy::option_if_let_else, reason = "Clippy bug")]
    if let Some(value) = strings.get(value) {
        RC::clone(value)
    } else {
        let value = RC::from(value);
        strings.insert(RC::clone(&value));
        value
    }
}

#[inline]
unsafe fn parse_string(cursor: &mut Cursor<'_>, strings: &mut InternedStrings) -> RC<str> {
    // SAFETY: assumes input is valid JSON
    intern(unsafe { cursor.string_ascii_unchecked::<OPTS>() }, strings)
}

#[inline]
unsafe fn parse_i32(cursor: &mut Cursor<'_>) -> i32 {
    // SAFETY: assumes valid JSON
    let num = unsafe { cursor.number_unchecked::<OPTS>() };
    // SAFETY: assumes valid JSON
    (unsafe { num.as_i64_unchecked() }) as i32
}

#[inline]
unsafe fn parse_f64(cursor: &mut Cursor<'_>) -> f64 {
    // SAFETY: assumes valid JSON
    unsafe { cursor.number_unchecked::<OPTS>() }.as_f64()
}

#[inline]
unsafe fn parse_signal(
    cursor: &mut Cursor<'_>, strings: &mut InternedStrings, prev_types: &mut Vec<RC<str>>,
) -> SignalRepr {
    // SAFETY: assumes schema-correct + ordered JSON
    unsafe { cursor.expect_first_key_length_unchecked::<OPTS>(const { "type".len() }) };

    // SAFETY: assumes valid JSON
    let type_ = unsafe { cursor.string_ascii_unchecked::<OPTS>() };

    #[allow(clippy::option_if_let_else, reason = "Borrow")]
    let type_ = if let Some(value) = prev_types.iter().rfind(|t| t.as_ref() == type_) {
        RC::clone(value)
    } else {
        let value = RC::from(type_);
        prev_types.push(RC::clone(&value));
        value
    };

    // SAFETY: assumes schema-correct + ordered JSON
    unsafe { cursor.expect_next_key_length_unchecked::<OPTS>(const { "name".len() }) };
    // SAFETY: assumes valid JSON
    let name = unsafe { parse_string(cursor, strings) };

    // SAFETY: assumes schema-correct JSON
    unsafe { cursor.expect_end_key_unchecked::<OPTS>() };

    (type_, name)
}

unsafe fn parse_supply_area_distance(
    cursor: &mut Cursor<'_>, buf: &mut String, strings: &mut InternedStrings,
) -> Result<ElectricPoleSupplyAreaDistancePrototypeData, JsError> {
    let mut quality = None;
    let mut distance = None;

    // SAFETY: assumes valid JSON
    let mut key = unsafe { cursor.first_key_unchecked::<OPTS>(buf) };

    while let Some(key_value) = key {
        match key_value {
            // SAFETY: assumes valid JSON
            "quality" => quality = Some(unsafe { parse_string(cursor, strings) }),
            // SAFETY: assumes valid JSON
            "supply_area_distance" => distance = Some(unsafe { parse_f64(cursor) }),
            // SAFETY: assumes valid JSON
            _ => unsafe { cursor.skip_unchecked::<OPTS>() },
        }

        // SAFETY: assumes valid JSON
        key = unsafe { cursor.next_key_unchecked::<OPTS>(buf) };
    }

    Ok(ElectricPoleSupplyAreaDistancePrototypeData {
        quality:              quality.ok_or_js_err("Missing distance quality")?,
        supply_area_distance: distance.ok_or_js_err("Missing supply_area_distance")?,
    })
}

unsafe fn parse_electric_pole(
    cursor: &mut Cursor<'_>, buf: &mut String, strings: &mut InternedStrings,
) -> Result<ElectricPolePrototypeData, JsError> {
    let mut name = None;
    let mut distances = Vec::new();
    let mut tile_width = None;
    let mut tile_height = None;

    // safety: assumes valid JSON
    let mut key = unsafe { cursor.first_key_unchecked::<OPTS>(buf) };

    while let Some(key_value) = key {
        match key_value {
            // safety: assumes valid JSON
            "name" => name = Some(unsafe { parse_string(cursor, strings) }),
            "supply_area_distances" => {
                // safety: assumes valid JSON
                let mut more = unsafe { cursor.first_item_unchecked::<OPTS>() };

                while more {
                    // safety: assumes valid JSON
                    distances.push(unsafe { parse_supply_area_distance(cursor, buf, strings)? });
                    // safety: assumes valid JSON
                    more = unsafe { cursor.next_item_unchecked::<OPTS>() };
                }
            },
            // safety: assumes valid JSON
            "tile_width" => tile_width = Some(unsafe { parse_i32(cursor) }),
            // safety: assumes valid JSON
            "tile_height" => tile_height = Some(unsafe { parse_i32(cursor) }),
            // safety: assumes valid JSON
            _ => unsafe { cursor.skip_unchecked::<OPTS>() },
        }

        // safety: assumes valid JSON
        key = unsafe { cursor.next_key_unchecked::<OPTS>(buf) };
    }

    Ok(ElectricPolePrototypeData {
        name:                  name.ok_or_js_err("Missing pole name")?,
        supply_area_distances: distances.into_boxed_slice(),
        tile_width:            tile_width.ok_or_js_err("Missing tile_width")?,
        tile_height:           tile_height.ok_or_js_err("Missing tile_height")?,
    })
}

#[crate::perf("Populate prototype data")]
pub fn load_data(data_json: &[u8]) -> Result<(), JsError> {
    SIGNAL_DATA.replace(None); // Clear previous signal data

    let mut data = PROTOTYPE_DATA.borrow_mut();

    data.blacklist_signals.clear();
    data.electric_poles.clear();
    data.signals.clear();

    // safety: assumes valid JSON
    let mut cursor = unsafe { Cursor::from_bytes_unchecked(data_json) };

    let mut buf = String::new();

    let mut types = Vec::<RC<str>>::with_capacity(8);
    let mut strings = InternedStrings::with_hasher(<_>::default());
    let mut qualities = IndexSet::<RC<str>, _>::with_hasher(FixedState::default());
    let mut signals = IndexSet::<SignalRepr, _>::with_hasher(FixedState::default());

    // SAFETY: assumes valid JSON
    let mut key = unsafe { cursor.first_key_unchecked::<OPTS>(&mut buf) };

    while let Some(key_value) = key {
        match key_value {
            "qualities" => {
                // safety: assumes valid JSON
                let mut more = unsafe { cursor.first_item_unchecked::<OPTS>() };
                while more {
                    // SAFETY: assumes valid JSON
                    qualities.insert(unsafe { parse_string(&mut cursor, &mut strings) });
                    // SAFETY: assumes valid JSON
                    more = unsafe { cursor.next_item_unchecked::<OPTS>() };
                }
            },
            "signals" => {
                // safety: assumes valid JSON
                let mut more = unsafe { cursor.first_item_unchecked::<OPTS>() };
                while more {
                    // SAFETY: assumes valid JSON
                    signals.insert(unsafe { parse_signal(&mut cursor, &mut strings, &mut types) });
                    // SAFETY: assumes valid JSON
                    more = unsafe { cursor.next_item_unchecked::<OPTS>() };
                }
            },
            "electric_poles" => {
                // safety: assumes valid JSON
                let mut more = unsafe { cursor.first_item_unchecked::<OPTS>() };
                while more {
                    // SAFETY: assumes valid JSON
                    let pole = unsafe { parse_electric_pole(&mut cursor, &mut buf, &mut strings) }?;
                    data.electric_poles.push(pole);
                    // SAFETY: assumes valid JSON
                    more = unsafe { cursor.next_item_unchecked::<OPTS>() };
                }
            },
            // safety: assumes valid JSON
            _ => unsafe { cursor.skip_unchecked::<OPTS>() },
        }

        // safety: assumes valid JSON
        key = unsafe { cursor.next_key_unchecked::<OPTS>(&mut buf) };
    }

    cursor.finish()?;

    // Add required signals and power pole signals.
    let mut blacklist_signals = Vec::new();

    for (type_, name) in (DEFAULT_SIGNALS.iter())
        .flat_map(|&(type_, names)| names.iter().map(move |&name| (type_, name)))
        .chain(data.electric_poles.iter().map(|pole| ("entity", pole.name.as_ref())))
    {
        let signal = (intern(type_, &mut strings), intern(name, &mut strings));
        if signals.insert(signal.clone()) {
            blacklist_signals.push(signal);
        }
    }

    #[crate::perf("Iterate signals")]
    {
        let mut out_signals = Vec::with_capacity(signals.len() * qualities.len());
        for (type_, name) in signals {
            for quality in &qualities {
                out_signals.push(RC::from(SignalID {
                    type_:   RC::clone(&type_),
                    name:    RC::clone(&name),
                    quality: RC::clone(quality),
                }));
            }
        }
        data.signals = out_signals.into_iter().collect();
    }

    data.blacklist_signals = (blacklist_signals.into_iter().map(|(type_, name)| {
        let ref_sig = SignalID::new(type_, name, DEFAULT_QUALITY.into());
        let signal = (data.signals.get(&RC::from(ref_sig.clone())))
            .ok_or_else(|| js_err!("Could not find blacklisted signal '{ref_sig:?}'"))?;

        Ok(RC::clone(signal))
    }))
    .collect::<Result<_, JsError>>()?;

    Ok(())
}

#[inline]
pub fn with_prototype_data<R>(f: impl FnOnce(&PrototypeData) -> R) -> R {
    let data = PROTOTYPE_DATA.borrow();
    f(&data)
}

#[inline]
#[allow(clippy::expect_used, reason = "Utility, should throw")]
pub fn with_signal_data<R>(f: impl FnOnce(&SignalData) -> R) -> R {
    let data = SIGNAL_DATA.borrow();
    f(&data.as_ref().expect("No signal data!").signal_data)
}

#[crate::perf("")]
pub fn init_signal_data(args: SignalDataCacheArgs) -> Result<(), JsError> {
    let heavy_optim_order = false;

    if SIGNAL_DATA.borrow().as_ref().is_some_and(|v| v.prev_args == args) {
        return Ok(());
    }

    let SignalDataCacheArgs { mode, signal_sorting, timing_signals } = args.clone();
    let mut signals: Box<_> = with_prototype_data(|data| {
        let mut blacklisted_sigs = data.blacklist_signals.clone();

        if !matches!(
            mode,
            Mode::LampGrid | Mode::Lamps | Mode::Static { timer: false, .. }
        ) {
            blacklisted_sigs.extend(timing_signals.into_values());
        }

        let filtered = data.signals.iter().filter(|&v| !blacklisted_sigs.contains(v));
        Ok::<_, JsError>(filtered.cloned().collect())
    })?;

    match signal_sorting {
        // Only sort by name (compressor really likes this)
        SignalSorting::Compression => {
            if heavy_optim_order {
                signals =
                    optimize_order(&signals).into_iter().map(|i| signals[i].clone()).collect();
            } else {
                signals.sort_by(|a, b| a.type_.cmp(&b.type_).then_with(|| a.name.cmp(&b.name)));
                signals.sort_by_key(|s| s.type_.len());
            }
        },
        // Sort by total length of the type + name + quality (actual smallest JSON)
        SignalSorting::Json => signals.sort_by_key(|s| {
            (match s.quality.as_ref() {
                DEFAULT_QUALITY => 0,
                q => q.len() + const { r#""quality":"","#.len() },
            }) + (match s.type_.as_ref() {
                DEFAULT_SIGNAL_TYPE => 0,
                t => t.len() + const { r#""type":"","#.len() },
            }) + s.name.len()
        }),
        _ => {},
    }
    signals.sort_by_key(|s| s.name.contains("parameter")); // Push "parameter" signals to end

    #[cfg(debug_assertions)]
    {
        log!(
            "{}",
            (signals.iter().map(|s| format!("{}.{},{}", s.type_, s.name, s.quality)))
                .collect::<Vec<_>>()
                .join("\n")
        );
    };

    let signal_data = (signals.into_iter().map(|signal| SignalDataEntry {
        // SAFETY: Valid JSON = Valid UTF8
        json: unsafe { str::from_boxed_utf8_unchecked(signal.serialize_to_json_bytes().into()) },
        signal,
    }))
    .collect();

    SIGNAL_DATA.replace(Some(SignalDataCache { signal_data, prev_args: args }));

    Ok(())
}

#[allow(clippy::unwrap_used, reason = "Util")]
fn optimize_order(signals: &[RC<SignalID>]) -> Box<[usize]> {
    struct SignalGroup<'a> {
        type_:   &'a str,
        name:    &'a str,
        indices: Vec<usize>,
        ngrams:  Box<[u32]>,
    }

    fn name_ngrams(bytes: &[u8]) -> Box<[u32]> {
        let width = bytes.len().min(3);

        if width == 0 {
            return Box::default();
        }

        let mut result: Box<_> = (bytes.windows(width).map(|w| {
            let mut value = (width as u32) << 24;
            for (i, &byte) in w.iter().enumerate() {
                value |= u32::from(byte) << (16 - i * 8);
            }
            value
        }))
        .collect();

        result.sort_unstable();
        result
    }

    /// Normalised Dice coefficient, scaled to `0..=1_000_000`.
    #[inline]
    #[must_use]
    const fn similarity(a: &[u32], b: &[u32]) -> u32 {
        if a.is_empty() || b.is_empty() {
            return 0;
        }

        let (mut i, mut j, mut common) = (0, 0, 0);

        while i < a.len() && j < b.len() {
            match a[i].cmp(&b[j]) {
                core::cmp::Ordering::Less => i += 1,
                core::cmp::Ordering::Greater => j += 1,
                core::cmp::Ordering::Equal => {
                    common += 1;
                    i += 1;
                    j += 1;
                },
            }
        }

        let numerator = 2_000_000_u64 * common as u64;
        let denominator = (a.len() + b.len()) as u64;
        numerator.div_euclid(denominator) as u32
    }

    #[inline]
    fn conflicts(a: &str, b: &str) -> u32 {
        a.as_bytes().iter().zip(b.as_bytes()).filter(|&(a, b)| a != b).count() as u32
    }

    let high_quality = false;

    // First, group quality variants by (type, name).
    let mut indices: Vec<_> = (0..signals.len()).collect();

    indices.sort_unstable_by(|&a, &b| {
        let a = &signals[a];
        let b = &signals[b];

        a.type_
            .cmp(&b.type_)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.quality.cmp(&b.quality))
    });

    let mut groups: Vec<SignalGroup<'_>> = Vec::new();

    for i in indices {
        let signal = &signals[i];
        let type_ = signal.type_.as_ref();
        let name = signal.name.as_ref();

        if let Some(group) = groups.last_mut()
            && group.type_ == type_
            && group.name == name
        {
            group.indices.push(i);
        } else {
            groups.push(SignalGroup {
                type_,
                name,
                indices: vec![i],
                ngrams: if high_quality || true {
                    name_ngrams(name.as_bytes())
                } else {
                    Box::default()
                },
            });
        }
    }

    let len = groups.len();

    if len == 0 {
        return Box::default();
    }

    // Find the most representative group to start with.
    let mut centrality = boxed_slice![0_u64; len];

    if high_quality || true {
        for i in 0..len {
            for j in i + 1..len {
                let score = u64::from(similarity(&groups[i].ngrams, &groups[j].ngrams));
                centrality[i] += score;
                centrality[j] += score;
            }
        }
    }

    let mut used = boxed_slice![false; len];
    let mut group_order = Vec::<usize>::with_capacity(len);
    let mut current: usize = if high_quality || true {
        centrality.iter().enumerate().max_by_key(|&(_, score)| score).unwrap().0
    } else {
        0_usize
    };

    log!("{centrality:?}");

    let avg_centrality = (centrality.iter().copied().map(u128::from).sum::<u128>())
        .div_euclid(centrality.len() as u128) as u64;

    used[current] = true;
    group_order.push(current);

    // Greedily find the most similar remaining group.
    while group_order.len() < len {
        let previous = &groups[current];

        let mut best = None;
        let mut best_score = Default::default();

        for i in 0..len {
            if used[i] {
                continue;
            }

            let candidate = &groups[i];
            let score = (
                if high_quality {
                    u64::from(similarity(&previous.ngrams, &candidate.ngrams))
                } else {
                    u64::from(u32::MAX - conflicts(previous.name, candidate.name))
                },
                previous.type_ == candidate.type_,
            );

            if best.is_none() || score > best_score {
                best = Some(i);
                best_score = score;
            }
        }

        current = best.unwrap();
        used[current] = true;
        group_order.push(current);
    }

    // Flatten groups. Quality variants remain adjacent.
    let mut result = Vec::<usize>::with_capacity(signals.len());

    for group_index in group_order {
        result.extend_from_slice(&groups[group_index].indices);
    }

    result.into_boxed_slice()
}
