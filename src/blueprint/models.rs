#![allow(dead_code, reason = "Satisfy Factorio Lua API")]
#![allow(clippy::struct_field_names, reason = "Factorio Lua API")]

use ordered_float::NotNan;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tsify::Tsify;
use wasm_bindgen::prelude::*;

use super::dvec2_xy;
use crate::blueprint::data::{PrototypeData, with_prototype_data};
use crate::blueprint::prelude::*;
use crate::prelude::*;
use crate::util::{hash_f64, is_default, is_none_or_default, raw_value_from_buf};

pub struct ObjectGeneratorMetadata {
    pub wires:      Wires,
    pub next_ent_n: u32,
}

#[rustfmt::skip]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify)]
pub enum ArithmeticCombinatorParameterOperation {
    #[default]
    #[serde(rename = "*"  )] Mul,
    #[serde(rename = "/"  )] Div,
    #[serde(rename = "+"  )] Add,
    #[serde(rename = "-"  )] Sub,
    #[serde(rename = "%"  )] Mod,
    #[serde(rename = "^"  )] Pow,
    #[serde(rename = "<<" )] Shl,
    #[serde(rename = ">>" )] Shr,
    #[serde(rename = "AND")] And,
    #[serde(rename = "OR" )] Or ,
    #[serde(rename = "XOR")] Xor,
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct ArithmeticCombinatorParameters {
    /// First signal to use in an operation. If not specified, the second
    /// argument will be the value of ``first_constant``.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_signal:           Option<RC<SignalID>>,
    /// Which circuit networks (red/green) to read ``first_signal`` from.
    /// Defaults to both.
    #[serde(default, skip_serializing_if = "is_default")]
    pub first_signal_networks:  CircuitNetworkSelection,
    /// When not specified, defaults to "*".
    #[serde(default, skip_serializing_if = "is_default")]
    pub operation:              ArithmeticCombinatorParameterOperation,
    /// Second signal to use in an operation. If not specified, the second
    /// argument will be the value of ``second_constant``.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_signal:          Option<RC<SignalID>>,
    /// Which circuit networks (red/green) to read ``second_signal`` from.
    /// Defaults to both.
    #[serde(default, skip_serializing_if = "is_default")]
    pub second_signal_networks: CircuitNetworkSelection,
    /// Constant to use as the second argument of the operation. Has no effect
    /// when ``second_signal`` is set. Defaults to 0.
    #[serde(default, skip_serializing_if = "is_default")]
    pub second_constant:        i32,
    /// Specifies the signal to output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_signal:          Option<RC<SignalID>>,
}
impl ArithmeticCombinatorParameters {
    pub const fn swap_networks(&mut self) {
        self.first_signal_networks.swap();
        self.second_signal_networks.swap();
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct Blueprint {
    pub blueprint: BlueprintInner,
}
impl Blueprint {
    /// Deserializes from an encoded base64 JSON blueprint to a [`Blueprint`].
    pub fn from_blueprint<T: AsRef<[u8]>>(src: T) -> JsResult<Self> {
        use base64::Engine as _;

        // Create a base64 decoder with the removed version prefix
        let b64 = base64::engine::general_purpose::STANDARD.decode(&src.as_ref()[1..])?;
        let zlib = flate2::read::ZlibDecoder::new(&*b64);

        Self::from_json_reader(zlib)
    }
    pub fn from_json(json: &str) -> JsResult<Self> {
        serde_json::from_str::<Self>(json).map_js_err("Could not load Blueprint from json")
    }
    pub fn from_json_reader<R: io::Read + Sized>(reader: R) -> JsResult<Self> {
        serde_json::from_reader(reader).map_js_err("Could not load Blueprint from reader")
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct BlueprintBook {
    pub icons:          Option<Box<[Icon]>>,
    pub active_index:   u32,
    pub blueprint_book: BlueprintBookInner,
    pub item:           String,
    pub label:          Option<String>,
    pub version:        Option<u64>,
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct BlueprintBookInner {
    pub blueprints: Box<[Blueprint]>,
}

macro_rules! blueprint_entity_property {
    ($name:ident, &str) => {
        paste::paste! {
            #[must_use]
            pub fn [<$name:snake>](&self) -> Option<&str> {
                for p in &self.properties {
                    if let BlueprintEntityProperty::$name(ref v) = *p {
                        return Some(v);
                    }
                }
                None
            }
            pub fn [<set_ $name:snake>]<S: Into<String>>(&mut self, v: S) {
                for p in &mut self.properties {
                    if let BlueprintEntityProperty::$name(ref mut t) = *p {
                        *t = v.into();
                        return;
                    }
                }
                let mut properties = core::mem::take(&mut self.properties).into_vec();
                properties.push(BlueprintEntityProperty::$name(v.into()));
                self.properties = properties.into();
            }
            #[inline]
            #[must_use = concat!("Use set_", stringify!([<$name:snake>]), "() instead if you don't use for chaining")]
            pub fn [<with_ $name:snake>]<S: Into<String>>(mut self, v: S) -> Self {
                self.[<set_ $name:snake>](v);
                self
            }
        }
    };
    ($name:ident, $typ: ty) => {
        paste::paste! {
            #[must_use]
            pub fn [<$name:snake>](&self) -> Option<$typ> {
                for p in &self.properties {
                    if let BlueprintEntityProperty::$name(ref v) = *p {
                        return Some(v).cloned();
                    }
                }
                None
            }
            #[must_use]
            pub fn [<$name:snake _mut>](&mut self) -> Option<&mut $typ> {
                for p in &mut self.properties {
                    if let BlueprintEntityProperty::$name(ref mut v) = *p {
                        return Some(v);
                    }
                }
                None
            }
            pub fn [<set_ $name:snake>](&mut self, v: $typ) {
                for p in &mut self.properties {
                    if let BlueprintEntityProperty::$name(ref mut t) = *p {
                        *t = v;
                        return;
                    }
                }
                let mut properties = core::mem::take(&mut self.properties).into_vec();
                properties.push(BlueprintEntityProperty::$name(v.to_owned()));
                self.properties = properties.into();
            }
            #[inline]
            #[must_use = concat!("Use set_", stringify!([<$name:snake>]), "() instead if you don't use for chaining")]
            pub fn [<with_ $name:snake>](mut self, v: $typ) -> Self {
                self.[<set_ $name:snake>](v);
                self
            }
        }
    };
}

#[derive(Clone, Debug, Default)]
pub struct BlueprintDeciderCombinatorEntity {
    pub entity_number: u32,
    pub direction:     u8,
    pub position:      DVec2,
    pub conditions:    Box<[DeciderCombinatorCondition]>,
    pub indices:       Box<[(usize, i32)]>,
}
impl BlueprintDeciderCombinatorEntity {
    #[inline]
    pub fn maybe_swap_networks(&mut self) {
        self.conditions.iter_mut().for_each(|conds| conds.swap_networks());
    }

    #[inline]
    #[allow(clippy::unwrap_used, reason = "Convenience")]
    pub fn serialize_to_json_bytes(&self, buffer: &mut Vec<u8>, signal_data: &SignalData) {
        let mut itoa_buf = itoa::Buffer::new();
        let mut ryu_buf = ryu::Buffer::new();

        buffer.extend_from_slice(b"{\"name\":\"");
        buffer.extend_from_slice(const { DEC_CB.as_bytes() });
        buffer.extend_from_slice(b"\",\"entity_number\":");
        buffer.extend_from_slice(itoa_buf.format(self.entity_number).as_bytes());

        if self.direction != 0 {
            buffer.extend_from_slice(b",\"direction\":");
            buffer.extend_from_slice(itoa_buf.format(self.direction).as_bytes());
        }

        buffer.extend_from_slice(b",\"position\":[");
        buffer.extend_from_slice(ryu_buf.format_finite(self.position.x).as_bytes());
        buffer.push(b',');
        buffer.extend_from_slice(ryu_buf.format_finite(self.position.y).as_bytes());
        buffer.extend_from_slice(b"],\"control_behavior\":{\"decider_conditions\":{");

        if !self.conditions.is_empty() {
            buffer.extend_from_slice(b"\"conditions\":");
            serde_json::to_writer(&mut *buffer, &self.conditions).unwrap();
        }

        if !self.indices.is_empty() {
            buffer.extend_from_slice(if self.conditions.is_empty() {
                b"\"outputs\":["
            } else {
                b",\"outputs\":["
            });

            for (i, &(indice, constant)) in self.indices.iter().enumerate() {
                if i > 0 {
                    buffer.extend_from_slice(b"},{\"signal\":");
                } else {
                    buffer.extend_from_slice(b"{\"signal\":");
                }

                buffer.extend_from_slice(signal_data[indice].json.as_bytes());
                buffer.extend_from_slice(br#","copy_count_from_input":false,"constant":"#);
                buffer.extend_from_slice(itoa_buf.format(constant).as_bytes());
            }

            buffer.extend_from_slice(b"}]");
        }
        buffer.extend_from_slice(b"}}}");
    }
}

/// The representation of an entity inside of a blueprint.
#[derive(Clone, Debug, Default, PartialEq, Tsify)]
pub struct BlueprintEntity {
    /// The entity's unique identifier in the blueprint.
    pub entity_number: u32,
    /// Reference to the prototype name + quality of the Entity
    signal_ref:        RC<SignalID>,
    /// The position of the entity.
    #[serde(with = "dvec2_xy")]
    pub position:      DVec2,
    pub properties:    Box<[BlueprintEntityProperty]>,
}
impl BlueprintEntity {
    /// Create a new entity with default None values for optional fields
    #[inline]
    #[must_use]
    #[expect(clippy::unwrap_used, reason = "Convenience function that should panic!")]
    pub fn new(entity_number: u32, name: &str, position: DVec2) -> Self {
        let properties = boxed_slice![];
        let signal_ref = SignalID::intern("entity", name).unwrap();
        Self { entity_number, signal_ref, position, properties }
    }

    /// Create a new entity with default None values for optional fields
    #[inline]
    #[must_use]
    pub fn new_from_signal(
        entity_number: u32, signal: impl Into<RC<SignalID>>, position: DVec2,
    ) -> Self {
        let properties = boxed_slice![];
        let signal_ref = signal.into();
        Self { entity_number, signal_ref, position, properties }
    }

    blueprint_entity_property!(AlwaysOn, bool);
    blueprint_entity_property!(Color, Color);
    blueprint_entity_property!(ControlBehavior, ControlBehavior);
    blueprint_entity_property!(CustomTag, &str);
    blueprint_entity_property!(Direction, u8);
    blueprint_entity_property!(PlayerDescription, &str);

    #[inline]
    #[must_use]
    pub fn has_custom_tag(&self, v: &'static str) -> bool {
        (self.properties.iter())
            .any(|p| matches!(p, BlueprintEntityProperty::CustomTag(t) if *t == v))
    }

    #[inline]
    #[must_use]
    pub fn name(&self) -> RC<str> {
        RC::clone(&self.signal_ref.name)
    }
}
impl Serialize for BlueprintEntity {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let mut state =
            serializer.serialize_struct("BlueprintEntity", 4 + self.properties.len())?;

        {
            let quality = self.signal_ref.quality.as_ref();
            if quality == DEFAULT_QUALITY {
                state.skip_field("quality")
            } else {
                state.serialize_field("quality", quality)
            }
        }?;

        state.serialize_field("name", &self.signal_ref.name)?;
        state.serialize_field("entity_number", &self.entity_number)?;
        state.serialize_field("position", &self.position)?;

        for property in &self.properties {
            match *property {
                BlueprintEntityProperty::Direction(ref v) => {
                    if *v == 0 {
                        state.skip_field("direction")
                    } else {
                        state.serialize_field("direction", v)
                    }
                },
                BlueprintEntityProperty::ControlBehavior(ref v) => {
                    state.serialize_field("control_behavior", v)
                },
                BlueprintEntityProperty::Color(ref v) => state.serialize_field("color", v),
                BlueprintEntityProperty::AlwaysOn(ref v) => {
                    if core::hint::likely(*v) {
                        state.serialize_field("always_on", RawValue::TRUE)
                    } else {
                        state.skip_field("always_on")
                    }
                },
                BlueprintEntityProperty::PlayerDescription(ref v) => {
                    state.serialize_field("player_description", v)
                },
                BlueprintEntityProperty::CustomTag(..) => Ok(()),
            }?;
        }

        state.end()
    }
}
impl<'de> Deserialize<'de> for BlueprintEntity {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Entity {
            entity_number:      u32,
            name:               String,
            #[serde(with = "dvec2_xy")]
            position:           DVec2,
            direction:          Option<u8>,
            control_behavior:   Option<ControlBehavior>,
            player_description: Option<String>,
            quality:            Option<String>,
            always_on:          Option<bool>,
            color:              Option<Color>,
        }

        let en = Entity::deserialize(deserializer)?;
        let mut properties = Vec::new();

        if let Some(v) = en.direction {
            properties.push(BlueprintEntityProperty::Direction(v));
        }
        if let Some(v) = en.control_behavior {
            properties.push(BlueprintEntityProperty::ControlBehavior(v));
        }
        if let Some(v) = en.player_description {
            properties.push(BlueprintEntityProperty::PlayerDescription(v));
        }
        if let Some(v) = en.always_on {
            properties.push(BlueprintEntityProperty::AlwaysOn(v));
        }
        if let Some(v) = en.color {
            properties.push(BlueprintEntityProperty::Color(v));
        }

        Ok(Self {
            signal_ref:    SignalID::intern_with_quality("entity", &en.name, en.quality.as_deref())
                .map_err(|e| serde::de::Error::custom(format!("Could not parse signal: {e:?}")))?,
            entity_number: en.entity_number,
            position:      en.position,
            properties:    properties.into_boxed_slice(),
        })
    }
}
impl Eq for BlueprintEntity {}
impl core::hash::Hash for BlueprintEntity {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.entity_number.hash(state);
        self.signal_ref.hash(state);
        hash_f64(self.position.x, state);
        hash_f64(self.position.y, state);
        self.properties.hash(state);
    }
}
impl Ord for BlueprintEntity {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        (self.entity_number.cmp(&other.entity_number))
            .then_with(|| self.signal_ref.cmp(&other.signal_ref))
            .then_with(|| self.properties.cmp(&other.properties))
            .then_with(|| self.position.x.total_cmp(&other.position.x))
            .then_with(|| self.position.y.total_cmp(&other.position.y))
    }
}
impl_auto_partial_ord!(BlueprintEntity);

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify)]
pub enum BlueprintEntityProperty {
    AlwaysOn(bool),
    Color(Color),
    ControlBehavior(ControlBehavior),
    #[serde(skip)]
    CustomTag(String),
    /// The direction the entity is facing. Only present for entities that can
    /// face in different directions and when the entity is not facing
    /// north.
    Direction(u8),
    PlayerDescription(String),
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct BlueprintInner {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub icons:       Option<Box<[Icon]>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub entities:    Box<[BlueprintEntity]>,
    #[serde(default, skip_serializing_if = "is_none_or_default")]
    pub wires:       Option<Wires>,
    pub item:        String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label:       Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<Color>,
    pub version:     u64,
}

/// Low level construct with basic JSON serialisation options that bypasses serde and allows direct
/// JSON serialisation.
///
/// Only designed for serialisation.
pub struct BlueprintLampEntity {
    pub entity_number: u32,
    pub position:      DVec2,
    pub json_bytes:    Box<[u8]>,
    pub mode:          BlueprintLampEntityMode,
}
impl BlueprintLampEntity {
    #[inline]
    pub fn serialize_to_json_bytes(&self, output: &mut Vec<u8>) {
        let mut itoa_buf = itoa::Buffer::new();

        output.extend_from_slice(br#"{"name":"small-lamp","always_on":true,"entity_number":"#);
        output.extend_from_slice(itoa_buf.format(self.entity_number).as_bytes());

        // Serialise position by truncating to i32 then adding .5 prefix manually
        // This is safe since Factorio internally uses `i32` coordinate positioning
        output.extend_from_slice(br#","position":["#);
        output.extend_from_slice(match self.position.x {
            -0.5 => b"-0",
            v => itoa_buf.format(v as i32).as_bytes(), // casting f64 to i32 truncates
        });
        output.extend_from_slice(b".5,");
        output.extend_from_slice(match self.position.y {
            -0.5 => b"-0",
            v => itoa_buf.format(v as i32).as_bytes(), // casting f64 to i32 truncates
        });

        match self.mode {
            BlueprintLampEntityMode::Static => {
                output.extend_from_slice(br#".5],"color":"#);
                output.extend_from_slice(&self.json_bytes);
                output.push(b'}');
            },
            BlueprintLampEntityMode::Mode1 => {
                output.extend_from_slice(
                    br#".5],"control_behavior":{"use_colors":true,"color_mode":1,"red_signal":"#,
                );
                output.extend_from_slice(&self.json_bytes);
                output.extend_from_slice(br#","green_signal":"#);
                output.extend_from_slice(&self.json_bytes);
                output.extend_from_slice(br#","blue_signal":"#);
                output.extend_from_slice(&self.json_bytes);
                output.extend_from_slice(b"}}");
            },
            BlueprintLampEntityMode::Mode2 => {
                output.extend_from_slice(
                    br#".5],"control_behavior":{"use_colors":true,"color_mode":2,"rgb_signal":"#,
                );
                output.extend_from_slice(&self.json_bytes);
                output.extend_from_slice(b"}}");
            },
        }
    }
}
pub enum BlueprintLampEntityMode {
    Static,
    Mode1,
    Mode2,
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Tsify)]
pub struct BlueprintLogisticFilter {
    pub index:      LogisticFilterIndex,
    #[serde(flatten)]
    signal_ref:     RC<SignalID>,
    /// The comparator for quality. nil if any quality.
    #[serde(default)]
    pub comparator: Option<ComparatorString>,
    #[serde(default)]
    pub count:      i32,
}
impl BlueprintLogisticFilter {
    #[inline]
    pub fn new<C: TryInto<ComparatorString>>(
        index: LogisticFilterIndex, signal_ref: &RC<SignalID>, comparator: C, count: i32,
    ) -> Result<Self, C::Error> {
        Ok(Self {
            index,
            signal_ref: RC::clone(signal_ref),
            comparator: Some(comparator.try_into()?),
            count,
        })
    }

    pub fn serialize_to_json_bytes(&self, output: &mut Vec<u8>) {
        let mut itoa_buf = itoa::Buffer::new();

        let name = self.signal_ref.name.as_bytes();
        let quality = self.signal_ref.quality.as_bytes();
        let type_ = self.signal_ref.type_.as_bytes();

        if type_ == b"item" {
            output.extend_from_slice(b"{\"name\":\"");
        } else {
            output.extend_from_slice(b"{\"type\":\"");
            output.extend_from_slice(type_);
            output.extend_from_slice(b"\",\"name\":\"");
        }
        output.extend_from_slice(name);

        // Quality always need to be serialised, even if it is `"normal"`
        output.extend_from_slice(b"\",\"quality\":\"");
        output.extend_from_slice(quality);
        output.push(b'\"');

        if let Some(comparator) = self.comparator {
            // comparator.as_json_bytes() already wraps value in "" + ASCII-escaped raw byte string
            output.extend_from_slice(b",\"comparator\":");
            output.extend_from_slice(comparator.as_json_bytes());
        }
        if self.count != 0 {
            output.extend_from_slice(b",\"count\":");
            output.extend_from_slice(itoa_buf.format(self.count).as_bytes());
        }
        output.extend_from_slice(b",\"index\":");
        output.extend_from_slice(itoa_buf.format(self.index).as_bytes());
        output.push(b'}');
    }
}
impl Serialize for BlueprintLogisticFilter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut buf = Vec::<u8>::new();
        self.serialize_to_json_bytes(&mut buf);
        // SAFETY: Valid JSON
        unsafe { raw_value_from_buf(&buf) }.serialize(serializer)
    }
}

const fn bool_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde")]
const fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Tsify, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[tsify(type = "CircuitNetworkSelection")]
struct CircuitNetworkSelectionRepr {
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub red:   bool,
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub green: bool,
}

const impl From<CircuitNetworkSelectionRepr> for CircuitNetworkSelection {
    fn from(value: CircuitNetworkSelectionRepr) -> Self {
        let mut obj = Self::NONE;
        obj.set_green(value.green);
        obj.set_red(value.red);
        obj
    }
}
const impl From<CircuitNetworkSelection> for CircuitNetworkSelectionRepr {
    fn from(value: CircuitNetworkSelection) -> Self {
        Self { red: value.red(), green: value.green() }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct CircuitNetworkSelection(u8);
impl CircuitNetworkSelection {
    #[inline]
    #[must_use]
    pub const fn red(self) -> bool {
        self.0 & 1 != 0
    }
    #[inline]
    #[must_use]
    pub const fn green(self) -> bool {
        self.0 & 2 != 0
    }
    #[inline]
    pub const fn set_red(&mut self, value: bool) {
        self.0 = (self.0 & !1) | (value as u8);
    }
    #[inline]
    pub const fn set_green(&mut self, value: bool) {
        self.0 = (self.0 & !2) | ((value as u8) << 1);
    }

    pub const BOTH: Self = Self(Self::RED.0 | Self::GREEN.0);
    pub const GREEN: Self = Self(1 << 1);
    pub const NONE: Self = Self(0);
    pub const RED: Self = Self(1 << 0);

    #[inline]
    pub const fn swap(&mut self) {
        if self.red() != self.green() {
            self.0 ^= Self::BOTH.0;
        }
    }

    #[inline]
    #[must_use]
    pub const fn serialize_to_json_bytes(self) -> &'static [u8] {
        // Each network selection defaults to being on
        const REPRS: [&[u8]; 4] = [
            crate::json_literal!(br#"{"green":false,"red":false}"#),
            crate::json_literal!(br#"{"green":false}"#),
            crate::json_literal!(br#"{"red":false}"#),
            crate::json_literal!(b"{}"),
        ];

        // SAFETY: Undefined behavior if self.0 >= 4
        unsafe { REPRS.get_unchecked(self.0 as usize) }
    }
}
const impl Default for CircuitNetworkSelection {
    fn default() -> Self {
        Self::BOTH
    }
}
impl Serialize for CircuitNetworkSelection {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // SAFETY: Safe, JSON is valid
        unsafe { raw_value_from_buf(self.serialize_to_json_bytes()) }.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for CircuitNetworkSelection {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(CircuitNetworkSelectionRepr::deserialize(deserializer)?.into())
    }
}
const impl From<&str> for CircuitNetworkSelection {
    fn from(value: &str) -> Self {
        if value.eq_ignore_ascii_case("both") {
            Self::BOTH
        } else if value.eq_ignore_ascii_case("g") || value.eq_ignore_ascii_case("green") {
            Self::GREEN
        } else if value.eq_ignore_ascii_case("r") || value.eq_ignore_ascii_case("red") {
            Self::RED
        } else {
            Self::NONE
        }
    }
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Tsify)]
#[repr(C)]
pub struct Color {
    #[serde(default, skip_serializing_if = "is_default")]
    pub r: NotNan<f32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub g: NotNan<f32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub b: NotNan<f32>,
    #[serde(default = "Color::default_a", skip_serializing_if = "Color::is_default_a")]
    pub a: NotNan<f32>,
}
impl Color {
    #[inline]
    #[must_use]
    #[deprecated(
        since = "0.0.0",
        note = "Satisfies the Factorio Lua API. Table of red, green, blue, and alpha float values \
                between `0` and `1`. Alternatively, values can be from 0-255, they are \
                interpreted as such if at least one value is `> 1`. Prefer using from_rgba8() for \
                `u8` values from 0-255 or from_rgba() for f32 values."
    )]
    /// Color constructor as per the Factorio Lua API.
    ///
    /// Colors are not clamped.
    ///
    /// NaN is converted to `0.0`.
    pub const fn new(mut r: f32, mut g: f32, mut b: f32, a: Option<f32>) -> Self {
        if r > 1.0 || g > 1.0 || b > 1.0 || matches!(a, Some(a) if a > 1.0) {
            // Treat all values as 0-255
            r /= 255.0;
            g /= 255.0;
            b /= 255.0;

            Self::from_rgba([r, g, b, if let Some(a) = a { a / 255.0 } else { 0.0 }])
        } else {
            // Treat all values as 0.0 - 1.0
            Self::from_rgba([r, g, b, if let Some(a) = a { a } else { 0.0 }])
        }
    }

    #[inline]
    #[must_use]
    pub const fn default_a() -> NotNan<f32> {
        // SAFETY: Garunteed not NaN
        unsafe { NotNan::new_unchecked(1.0) }
    }

    #[inline]
    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde")]
    pub fn is_default_a(a: &NotNan<f32>) -> bool {
        (*a - const { Self::default_a() }).abs() < 0.0001
    }

    #[inline]
    #[must_use]
    pub const fn from_rgba(mut rgba: [f32; 4]) -> Self {
        rgba[0] = if rgba[0].is_nan() { 0.0 } else { rgba[0] };
        rgba[1] = if rgba[1].is_nan() { 0.0 } else { rgba[1] };
        rgba[2] = if rgba[2].is_nan() { 0.0 } else { rgba[2] };
        rgba[3] = if rgba[3].is_nan() { 0.0 } else { rgba[3] };

        // SAFETY: Garunteed not NaN
        unsafe { Self::from_rgba_unchecked(rgba) }
    }

    #[inline]
    #[must_use]
    pub const unsafe fn from_rgba_unchecked([r, g, b, a]: [f32; 4]) -> Self {
        Self {
            // SAFETY: Unchecked
            r: unsafe { NotNan::new_unchecked(r) },
            // SAFETY: Unchecked
            g: unsafe { NotNan::new_unchecked(g) },
            // SAFETY: Unchecked
            b: unsafe { NotNan::new_unchecked(b) },
            // SAFETY: Unchecked
            a: unsafe { NotNan::new_unchecked(a) },
        }
    }

    #[inline]
    #[must_use]
    pub const fn from_rgba8([r, g, b, a]: [u8; 4]) -> Self {
        // SAFETY: Fully safe, can never be NaN
        unsafe {
            Self::from_rgba_unchecked([f32::from(r), f32::from(g), f32::from(b), f32::from(a)])
        }
    }

    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let hex = hex.strip_prefix('#').unwrap_or(hex);
        if hex.len() != 6 {
            return None;
        }

        let [r, g, b] = [
            f32::from(u8::from_str_radix(&hex[0..2], 16).ok()?) / 255.0,
            f32::from(u8::from_str_radix(&hex[2..4], 16).ok()?) / 255.0,
            f32::from(u8::from_str_radix(&hex[4..6], 16).ok()?) / 255.0,
        ];

        // SAFETY: Garunteed safe, f32::from(u8) will never be NaN
        Some(unsafe { Self::from_rgba_unchecked([r, g, b, 1.0]) })
    }

    #[inline]
    #[must_use]
    pub fn serialize_to_json_bytes(&self) -> Vec<u8> {
        let mut ryu_buf = ryu::Buffer::new();
        let mut output = Vec::<u8>::new();

        output.push(b'[');
        output.extend_from_slice(ryu_buf.format_finite(self.r.into_inner()).as_bytes());
        output.push(b',');
        output.extend_from_slice(ryu_buf.format_finite(self.g.into_inner()).as_bytes());
        output.push(b',');
        output.extend_from_slice(ryu_buf.format_finite(self.b.into_inner()).as_bytes());

        if self.a != 1.0 {
            output.push(b',');
            output.extend_from_slice(ryu_buf.format_finite(self.a.into_inner()).as_bytes());
        }
        output.push(b']');
        output
    }

    #[inline]
    #[must_use]
    pub fn serialize_rgb8_to_json_bytes([r, g, b]: [u8; 3]) -> Vec<u8> {
        let mut itoa_buf = itoa::Buffer::new();
        let mut output = Vec::<u8>::with_capacity(13);

        output.push(b'[');
        output.extend_from_slice(itoa_buf.format(r).as_bytes());
        output.push(b',');
        output.extend_from_slice(itoa_buf.format(g).as_bytes());
        output.push(b',');
        output.extend_from_slice(itoa_buf.format(b).as_bytes());
        output.push(b']');

        output
    }
}
impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum ColorRaw {
            Array3([f32; 3]),
            Array4([f32; 4]),
            Object {
                r: f32,
                g: f32,
                b: f32,
                #[serde(default)]
                a: Option<f32>,
            },
        }

        let (r, g, b, a) = match ColorRaw::deserialize(deserializer)? {
            ColorRaw::Array3([r, g, b]) => (r, g, b, None),
            ColorRaw::Array4([r, g, b, a]) => (r, g, b, Some(a)),
            ColorRaw::Object { r, g, b, a } => (r, g, b, a),
        };

        #[allow(deprecated, reason = "Matches Factorio API")]
        Ok(Self::new(r, g, b, a))
    }
}

/// A string that specifies how the inputs should be compared.
///
/// While the API accepts both versions for "less/greater than or equal to" and
/// "not equal", it'll always return "≥", "≤" or "≠" respectively when reading
/// them back.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub enum ComparatorString {
    /// "equal to"
    #[serde(rename = "=")]
    Eq,
    /// "greater than"
    #[serde(rename = ">")]
    Gt,
    /// "lesser than"
    #[default]
    #[serde(rename = "<")]
    Lt,
    /// "greater than or equal to"
    #[serde(rename = "\u{2265}", alias = ">=")] // ≥
    Ge,
    /// "lesser than or equal to"
    #[serde(rename = "\u{2264}", alias = "<=")] // ≤
    Le,
    /// "not equal to"
    #[serde(rename = "\u{2260}", alias = "!=")] // ≠
    Ne,
}
impl core::str::FromStr for ComparatorString {
    type Err = JsError;
    fn from_str(other: &str) -> Result<Self, Self::Err> {
        Ok(match other.to_lowercase().as_str() {
            "=" | "==" | "eq" => Self::Eq,
            ">" | "gt" => Self::Gt,
            "<" | "lt" => Self::Lt,
            ">=" | "ge" | "gte" => Self::Ge,
            "<=" | "le" | "lte" => Self::Le,
            "!=" | "^" | "ne" | "neq" => Self::Ne,
            _ => err_js!("Attempted to parse unknown ComparatorString '{other}'"),
        })
    }
}
impl TryFrom<&str> for ComparatorString {
    type Error = JsError;
    fn try_from(other: &str) -> Result<Self, Self::Error> {
        Ok(match other.to_lowercase().as_str() {
            "=" | "==" | "eq" => Self::Eq,
            ">" | "gt" => Self::Gt,
            "<" | "lt" => Self::Lt,
            ">=" | "ge" | "gte" => Self::Ge,
            "<=" | "le" | "lte" => Self::Le,
            "!=" | "^" | "ne" | "neq" => Self::Ne,
            _ => err_js!("Attempted to parse unknown ComparatorString '{other}'"),
        })
    }
}
impl ComparatorString {
    /// Returns the JSON-valid representation.
    ///
    /// Wrapped in quotes and ASCII-escaped.
    #[inline]
    #[must_use]
    pub const fn as_json_bytes(self) -> &'static [u8] {
        match self {
            Self::Eq => br#""=""#,
            Self::Gt => br#"">""#,
            Self::Lt => br#""<""#,
            Self::Ge => br#""\u2265""#,
            Self::Le => br#""\u2264""#,
            Self::Ne => br#""\u2260""#,
        }
    }

    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Gt => ">",
            Self::Lt => "<",
            Self::Ge => "\u{2265}",
            Self::Le => "\u{2264}",
            Self::Ne => "\u{2260}",
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify)]
#[serde(untagged)]
pub enum ControlBehavior {
    ArithmeticCombinator {
        arithmetic_conditions: ArithmeticCombinatorParameters,
    },
    ConstantCombinator {
        sections: LogisticSections,
    },
    DeciderCombinator {
        decider_conditions: DeciderCombinatorParameters,
    },
    Lamp {
        /// Defaults to false.
        #[serde(default, skip_serializing_if = "is_default")]
        use_colors:   bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        red_signal:   Option<RC<SignalID>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        green_signal: Option<RC<SignalID>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blue_signal:  Option<RC<SignalID>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rgb_signal:   Option<RC<SignalID>>,
        /// Defaults to ``defines.control_behavior.lamp.color_mapping``.
        color_mode:   i8,
    },
}
impl ControlBehavior {
    #[inline]
    #[must_use]
    pub const fn arithmetic(arithmetic_conditions: ArithmeticCombinatorParameters) -> Self {
        Self::ArithmeticCombinator { arithmetic_conditions }
    }

    #[inline]
    #[must_use]
    pub const fn decider(decider_conditions: DeciderCombinatorParameters) -> Self {
        Self::DeciderCombinator { decider_conditions }
    }

    #[inline]
    pub fn maybe_swap_networks(&mut self) {
        match *self {
            // This actually swaps outputs + inputs, it's just named weirdly in Factorio
            Self::DeciderCombinator { decider_conditions: ref mut conds } => conds.swap_networks(),
            Self::ArithmeticCombinator { arithmetic_conditions: ref mut conds } => {
                conds.swap_networks();
            },
            _ => {},
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub enum CompareTypeString {
    #[serde(rename = "and")]
    And,
    #[serde(rename = "or")]
    Or,
}
const impl Default for CompareTypeString {
    fn default() -> Self {
        Self::Or
    }
}
const impl From<&str> for CompareTypeString {
    fn from(value: &str) -> Self {
        match value {
            "&" | "&&" => Self::And,
            x if x.eq_ignore_ascii_case("both") => Self::And,
            _ => Self::default(),
        }
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct DeciderCombinatorCondition {
    /// Defaults to blank
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_signal:          Option<RC<SignalID>>,
    /// Which circuit networks (red/green) to read ``first_signal`` from.
    /// Defaults to both.
    #[serde(default, skip_serializing_if = "is_default")]
    pub first_signal_networks: CircuitNetworkSelection,
    /// Constant to compare ``first_signal`` to. Has no effect when
    /// ``second_signal`` is set. When neither ``second_signal`` nor
    /// constant are specified, the effect is as though constant were
    /// specified with the value 0.
    #[serde(default, skip_serializing_if = "is_default")]
    pub constant:              Option<i32>,
    /// Specifies how the inputs should be compared. If not specified, defaults
    /// to "<".
    #[serde(default, skip_serializing_if = "is_default")]
    pub comparator:            ComparatorString,
    /// Tells how this condition is compared with the preceding conditions in
    /// the corresponding conditions array. Defaults to "or".
    #[serde(default, skip_serializing_if = "is_default")]
    pub compare_type:          CompareTypeString,
}
impl DeciderCombinatorCondition {
    pub fn new(
        first_signal: impl Into<RC<SignalID>>, constant: i32,
        comparator: impl Into<ComparatorString>,
    ) -> Self {
        Self {
            first_signal:          Some(first_signal.into()),
            constant:              Some(constant),
            comparator:            comparator.into(),
            compare_type:          const { CompareTypeString::default() },
            first_signal_networks: CircuitNetworkSelection::BOTH,
        }
    }

    #[must_use]
    pub fn with_compare_type<C: Into<CompareTypeString>>(mut self, compare_type: C) -> Self {
        self.compare_type = compare_type.into();
        self
    }

    #[must_use]
    pub fn with_first_signal_networks<N: Into<CircuitNetworkSelection>>(
        mut self, networks: N,
    ) -> Self {
        self.first_signal_networks = networks.into();
        self
    }

    #[inline]
    pub const fn swap_networks(&mut self) {
        self.first_signal_networks.swap();
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct DeciderCombinatorOutput {
    /// Specifies a signal to output.
    pub signal:                RC<SignalID>,
    /// Defaults to true. When false, will output the value from constant for
    /// the given ``output_signal``.
    #[serde(
        default = "DeciderCombinatorOutput::default_copy_count_from_input",
        skip_serializing_if = "DeciderCombinatorOutput::is_default_copy_count_from_input"
    )]
    pub copy_count_from_input: bool,
    /// The value to output when not copying input. Defaults to 1.
    #[serde(
        default = "DeciderCombinatorOutput::default_constant",
        skip_serializing_if = "DeciderCombinatorOutput::is_default_constant"
    )]
    pub constant:              i32,
    /// Sets which input network to read the value of signal from if
    /// ``copy_count_from_input`` is true. Defaults to both.
    #[serde(default, skip_serializing_if = "is_default")]
    pub networks:              CircuitNetworkSelection,
}
impl DeciderCombinatorOutput {
    pub fn new(signal: impl Into<RC<SignalID>>, constant: Option<i32>) -> Self {
        Self {
            copy_count_from_input: constant.is_none(),
            constant:              constant.unwrap_or(Self::default_constant()),
            signal:                signal.into(),
            networks:              CircuitNetworkSelection::BOTH,
        }
    }

    #[must_use]
    pub const fn default_constant() -> i32 {
        1
    }
    #[must_use]
    pub const fn default_copy_count_from_input() -> bool {
        true
    }

    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde")]
    pub const fn is_default_constant(constant: &i32) -> bool {
        *constant == const { Self::default_constant() }
    }
    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde")]
    pub const fn is_default_copy_count_from_input(copy_count_from_input: &bool) -> bool {
        *copy_count_from_input == const { Self::default_copy_count_from_input() }
    }

    #[must_use]
    pub fn with_networks(mut self, networks: impl Into<CircuitNetworkSelection>) -> Self {
        self.networks = networks.into();
        self
    }

    #[inline]
    pub const fn swap_networks(&mut self) {
        self.networks.swap();
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct DeciderCombinatorParameters {
    /// List of conditions.
    #[serde(default, skip_serializing_if = "is_default")]
    pub conditions: Box<[DeciderCombinatorCondition]>,
    /// List of outputs.
    #[serde(default, skip_serializing_if = "is_default")]
    pub outputs:    Box<[DeciderCombinatorOutput]>,
}
impl DeciderCombinatorParameters {
    pub fn swap_networks(&mut self) {
        self.outputs.iter_mut().for_each(DeciderCombinatorOutput::swap_networks);
        self.conditions.iter_mut().for_each(DeciderCombinatorCondition::swap_networks);
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct Icon {
    pub signal: RC<SignalID>,
    pub index:  u32,
}

pub type LogisticFilterIndex = u16;

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Tsify)]
pub struct LogisticSection {
    pub index:   u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub filters: Box<[BlueprintLogisticFilter]>,
}
impl Serialize for LogisticSection {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut buf = Vec::<u8>::new();
        let mut itoa_buf = itoa::Buffer::new();

        buf.extend_from_slice(br#"{"index":"#);
        buf.extend_from_slice(itoa_buf.format(self.index).as_bytes());
        buf.extend_from_slice(br#","filters":["#);

        for (i, f) in self.filters.iter().enumerate() {
            if i > 0 {
                buf.push(b',');
            }
            f.serialize_to_json_bytes(&mut buf);
        }

        buf.extend_from_slice(b"]}");

        // SAFETY: Valid JSON
        unsafe { raw_value_from_buf(&buf) }.serialize(serializer)
    }
}

#[derive(
    Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Tsify,
)]
pub struct LogisticSections {
    #[serde(default, skip_serializing_if = "is_default")]
    pub sections: Box<[LogisticSection]>,
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Tsify)]
pub struct SignalID {
    /// The type of the signal. If the [`type_`][Self::type_] is `"item"`, this will be nil when
    /// reading.
    #[serde(rename = "type")]
    pub type_:   RC<str>,
    /// The prototype name of the signal's quality. Defaults to `"normal"`.
    pub quality: RC<str>,
    /// Name of the prototype.
    pub name:    RC<str>,
}
impl SignalID {
    #[inline]
    #[must_use]
    pub const fn new(type_: RC<str>, name: RC<str>, quality: RC<str>) -> Self {
        Self { type_, quality, name }
    }

    /// Creates a new [`SignalID`] without any references to static [`RC`] data.
    #[inline]
    #[must_use]
    pub fn raw(type_: &str, name: &str, quality: &str) -> Self {
        Self {
            type_:   RC::from(type_),
            quality: RC::from(quality),
            name:    RC::from(name),
        }
    }

    /// Creates a new [`RC<SignalID>`] from the given [`type_`][Self::type_] and
    /// [`name`][Self::name].
    #[inline]
    pub fn intern(type_: &str, name: &str) -> JsResult<RC<Self>> {
        Self::new(type_.into(), name.into(), DEFAULT_QUALITY.into()).interned()
    }

    #[inline]
    pub fn intern_with_quality(
        type_: &str, name: &str, quality: Option<&str>,
    ) -> JsResult<RC<Self>> {
        let quality = quality.unwrap_or(DEFAULT_QUALITY);
        Self::new(type_.into(), name.into(), quality.into()).interned()
    }

    /// Creates data pointed to the static [`RC`] stored in signals on [`PrototypeData`].
    #[inline]
    pub fn interned(self) -> JsResult<RC<Self>> {
        with_prototype_data(|data| self.interned_on_prototype_data(data))
    }

    /// Creates data pointed to the static [`RC`] stored in signals on [`PrototypeData`].
    #[inline]
    pub fn with_quality(self, quality: Option<&str>) -> JsResult<RC<Self>> {
        let quality = quality.unwrap_or(DEFAULT_QUALITY);
        let sig = Self { quality: quality.into(), ..self };
        with_prototype_data(|data| sig.interned_on_prototype_data(data))
    }

    /// Creates data pointed to the static [`RC`] stored in signals on [`PrototypeData`].
    #[inline]
    pub fn interned_on_prototype_data(self, data: &PrototypeData) -> JsResult<RC<Self>> {
        let sig = data.signals.get(&self);
        let sig = sig.ok_or_else(|| js_err!("Could not find signal '{self:?}'"))?;
        Ok(RC::clone(sig))
    }

    #[inline]
    fn deserialize_fields<'de, D: serde::Deserializer<'de>>(
        deserializer: D, default_type: Option<&str>,
    ) -> Result<Self, D::Error> {
        let repr = SignalIDRepr::deserialize(deserializer).map_err(|e| {
            serde::de::Error::custom(format!("Could not deserialize SignalID: {e:?}"))
        })?;
        let type_ =
            (repr.type_.as_deref()).unwrap_or_else(|| default_type.unwrap_or(DEFAULT_SIGNAL_TYPE));
        let sig =
            Self::intern_with_quality(type_, &repr.name, repr.quality.as_deref()).map_err(|e| {
                serde::de::Error::custom(format!("Could not deserialize SignalID: {e:?}"))
            })?;
        Ok((*sig).clone())
    }

    #[inline]
    #[must_use]
    pub fn serialize_to_json_bytes(&self) -> Vec<u8> {
        let name = self.name.as_bytes();
        let quality = self.quality.as_bytes();
        let type_ = self.type_.as_bytes();

        let mut buf = Vec::<u8>::new();

        if type_ == b"item" {
            buf.extend_from_slice(br#"{"name":""#);
        } else {
            buf.extend_from_slice(br#"{"type":""#);
            buf.extend_from_slice(type_);
            buf.extend_from_slice(br#"","name":""#);
        }

        buf.extend_from_slice(name);

        if quality != b"normal" {
            buf.extend_from_slice(br#"","quality":""#);
            buf.extend_from_slice(quality);
        }

        buf.extend_from_slice(br#""}"#);

        buf
    }
}
impl Serialize for SignalID {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let json_bytes = self.serialize_to_json_bytes();

        // SAFETY: Valid JSON
        unsafe { raw_value_from_buf(&json_bytes) }.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for SignalID {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::deserialize_fields(deserializer, Some(DEFAULT_SIGNAL_TYPE))
    }
}
impl From<RC<Self>> for SignalID {
    fn from(val: RC<Self>) -> Self {
        RC::unwrap_or_clone(val)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalIDRepr {
    #[serde(default, rename = "type")]
    pub type_:   Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    pub name:    String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireConnectorId(u8);
impl WireConnectorId {
    #[inline]
    #[must_use]
    pub const fn pack(a: u8, b: u8) -> u8 {
        debug_assert!(a >= 1 && a <= 9, "Wire connector ID out of bounds");
        debug_assert!(b >= 1 && b <= 9, "Wire connector ID out of bounds");
        (a << 4) | b
    }

    #[inline]
    #[must_use]
    pub(crate) const fn swap_raw(wire_id: u8) -> u8 {
        match wire_id {
            1 => 2,
            2 => 1,
            3 => 4,
            4 => 3,
            _ => wire_id,
        }
    }

    #[inline]
    #[must_use]
    pub const fn unpack(value: u8) -> (u8, u8) {
        (value >> 4, value & 0x0F)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Tsify)]
pub struct Wires {
    pub(crate) entity_ids:  Vec<[u32; 2]>,
    pub(crate) should_swap: bool, /* We use a flag to determine if we should swap the wires when
                                   * serializing / converting to iterator */
    pub(crate) wire_ids:    Vec<u8>,
}
const impl Default for Wires {
    fn default() -> Self {
        Self {
            entity_ids:  Vec::new(),
            should_swap: false,
            wire_ids:    Vec::new(),
        }
    }
}
impl Wires {
    #[must_use]
    pub const fn new() -> Self {
        Self::default()
    }

    pub fn extend<T: IntoIterator<Item = [u32; 4]>>(&mut self, iter: T) {
        iter.into_iter().for_each(|w| self.push(w));
    }
    pub fn extend_from_slice(&mut self, other: &[[u32; 4]]) {
        self.extend(other.iter().copied());
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.wire_ids.is_empty()
    }

    #[inline]
    pub fn push(&mut self, wire: [u32; 4]) {
        self.entity_ids.push([wire[0], wire[2]]);
        self.wire_ids.push(WireConnectorId::pack(wire[1] as u8, wire[3] as u8));
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        debug_assert_eq!(
            self.entity_ids.len(),
            self.wire_ids.len(),
            "Lengths should match"
        );
        self.wire_ids.len()
    }

    #[inline]
    pub const fn swap_networks(&mut self) {
        self.should_swap ^= true;
    }

    #[inline]
    #[must_use]
    pub const fn unpack_item((ent_id, wire_id): ([u32; 2], u8), invert: bool) -> [u32; 4] {
        let (mut w1, mut w2) = WireConnectorId::unpack(wire_id);
        if invert {
            (w1, w2) = (WireConnectorId::swap_raw(w1), WireConnectorId::swap_raw(w2));
        }
        [ent_id[0], w1 as u32, ent_id[1], w2 as u32]
    }
}
impl IntoIterator for Wires {
    type Item = [u32; 4];
    type IntoIter = core::iter::Map<
        core::iter::Zip<alloc::vec::IntoIter<[u32; 2]>, alloc::vec::IntoIter<u8>>,
        fn(([u32; 2], u8)) -> [u32; 4],
    >;

    fn into_iter(self) -> Self::IntoIter {
        let iter = self.entity_ids.into_iter().zip(self.wire_ids);
        if self.should_swap {
            iter.map(|v| Self::unpack_item(v, true))
        } else {
            iter.map(|v| Self::unpack_item(v, false))
        }
    }
}
impl crate::util::IntoExactSizeIterator for Wires {}
impl Serialize for Wires {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq as _;

        let mut seq = serializer.serialize_seq(Some(self.entity_ids.len()))?;
        for entry in self.entity_ids.iter().copied().zip(self.wire_ids.iter().copied()) {
            seq.serialize_element(&Self::unpack_item(entry, self.should_swap))?;
        }
        seq.end()
    }
}
impl<'de> serde::Deserialize<'de> for Wires {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct WiresVisitor;
        impl<'de> serde::de::Visitor<'de> for WiresVisitor {
            type Value = Wires;

            fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
                formatter.write_str("a sequence of [u32; 4] wire entries")
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self, mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut wires = Wires::new();
                while let Some([e1, w1, e2, w2]) = seq.next_element::<[u32; 4]>()? {
                    wires.entity_ids.push([e1, e2]);
                    wires.wire_ids.push(WireConnectorId::pack(w1 as u8, w2 as u8));
                }
                Ok(wires)
            }
        }
        deserializer.deserialize_seq(WiresVisitor)
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &str = r#"
export type LogisticFilterIndex = number;
export type Wire = [number, number, number, number];
"#;
