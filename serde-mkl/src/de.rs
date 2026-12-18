use crate::{
    error::Error,
    parser::{ParsedMap, ParsedValue, parse_borrowed},
    value::{Map, Number, Value},
};
use serde::{
    Deserialize, Deserializer,
    de::{
        DeserializeOwned, DeserializeSeed, EnumAccess, IntoDeserializer, MapAccess, SeqAccess, VariantAccess, Visitor,
        value::BorrowedStrDeserializer,
    },
    forward_to_deserialize_any,
};
use std::{borrow::Cow, io::Read};

/// Parses MKL text and deserializes it into any `serde::Deserialize` type, borrowing unescaped strings zero-copy.
pub fn from_str<'de, T: Deserialize<'de>>(input: &'de str) -> Result<T, Error> {
    let parsed = parse_borrowed(input)?;

    T::deserialize(parsed)
}

/// Parses UTF-8 MKL bytes and deserializes them into any `serde::Deserialize` type, borrowing unescaped strings
/// zero-copy.
pub fn from_slice<'de, T: Deserialize<'de>>(bytes: &'de [u8]) -> Result<T, Error> {
    let input = std::str::from_utf8(bytes).map_err(|err| Error::serde(format!("invalid UTF-8: {err}")))?;

    from_str(input)
}

/// Reads MKL text from a reader and deserializes it into any `serde::DeserializeOwned` type.
pub fn from_reader<R: Read, T: DeserializeOwned>(mut reader: R) -> Result<T, Error> {
    let mut input = String::new();
    reader.read_to_string(&mut input)?;

    from_str(input.as_str())
}

/// Deserializes an owned MKL [`Value`] into any `serde::Deserialize` type.
pub fn from_value<'de, T: Deserialize<'de>>(value: Value) -> Result<T, Error> {
    T::deserialize(value)
}

/// Deserializes a borrowed MKL [`Value`] into any `serde::Deserialize` type (supporting borrowed `&'de str`).
pub fn from_value_ref<'de, T: Deserialize<'de>>(value: &'de Value) -> Result<T, Error> {
    T::deserialize(value)
}

impl<'de> Deserializer<'de> for ParsedValue<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Self::Null => visitor.visit_unit(),
            Self::Bool(value) => visitor.visit_bool(value),
            Self::Number(Number::Int(value)) => visitor.visit_i64(value),
            Self::Number(Number::Uint(value)) => visitor.visit_u64(value),
            Self::Number(Number::Float(value)) => visitor.visit_f64(value),
            Self::String(Cow::Borrowed(value)) => visitor.visit_borrowed_str(value),
            Self::String(Cow::Owned(value)) => visitor.visit_string(value),
            Self::List(list) => visitor.visit_seq(ParsedSeqAccess { iter: list.into_iter() }),
            Self::Map(map) => visitor.visit_map(ParsedMapAccess {
                iter: map.into_iter(),
                pending: None,
            }),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Self::Null => visitor.visit_none(),
            other => visitor.visit_some(other),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self {
            Self::String(variant) => visitor.visit_enum(ParsedEnumAccess { variant, value: None }),
            Self::Map(map) => {
                if map.len() != 1 {
                    return Err(Error::serde(format!(
                        "expected single-entry map for enum variant, found {} entries",
                        map.len()
                    )));
                }
                let Some((variant, value)) = map.into_iter().next() else {
                    return Err(Error::serde("expected single-entry map for enum variant"));
                };
                visitor.visit_enum(ParsedEnumAccess {
                    variant,
                    value: Some(value),
                })
            }
            _ => Err(Error::serde("expected string or single-entry map for enum")),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier
    }
}

struct ParsedSeqAccess<'de> {
    iter: std::vec::IntoIter<ParsedValue<'de>>,
}

impl<'de> SeqAccess<'de> for ParsedSeqAccess<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error> {
        self.iter.next().map(|value| seed.deserialize(value)).transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct ParsedMapAccess<'de> {
    iter: <ParsedMap<'de> as IntoIterator>::IntoIter,
    pending: Option<ParsedValue<'de>>,
}

impl<'de> MapAccess<'de> for ParsedMapAccess<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error> {
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some(value);
        match key {
            Cow::Borrowed(borrowed) => seed.deserialize(BorrowedStrDeserializer::<Error>::new(borrowed)),
            Cow::Owned(owned) => seed.deserialize(ParsedValue::String(Cow::Owned(owned))),
        }
        .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
        let value = self
            .pending
            .take()
            .ok_or_else(|| Error::serde("map value deserialized before key"))?;
        seed.deserialize(value)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct ParsedEnumAccess<'de> {
    variant: Cow<'de, str>,
    value: Option<ParsedValue<'de>>,
}

impl<'de> EnumAccess<'de> for ParsedEnumAccess<'de> {
    type Error = Error;
    type Variant = ParsedVariantAccess<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error> {
        let variant = match self.variant {
            Cow::Borrowed(borrowed) => seed.deserialize(BorrowedStrDeserializer::<Error>::new(borrowed))?,
            Cow::Owned(owned) => seed.deserialize(ParsedValue::String(Cow::Owned(owned)))?,
        };
        Ok((variant, ParsedVariantAccess { value: self.value }))
    }
}

struct ParsedVariantAccess<'de> {
    value: Option<ParsedValue<'de>>,
}

impl<'de> VariantAccess<'de> for ParsedVariantAccess<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.value {
            None | Some(ParsedValue::Null) => Ok(()),
            Some(_) => Err(Error::serde("expected unit variant without payload")),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected payload for newtype variant"))?;
        seed.deserialize(value)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected list payload for tuple variant"))?;
        Deserializer::deserialize_seq(value, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected map payload for struct variant"))?;
        Deserializer::deserialize_map(value, visitor)
    }
}

impl IntoDeserializer<'_, Error> for Value {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self::Deserializer {
        self
    }
}

impl<'de> IntoDeserializer<'de, Error> for &'de Value {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self::Deserializer {
        self
    }
}

impl<'de> Deserializer<'de> for Value {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Self::Null => visitor.visit_unit(),
            Self::Bool(value) => visitor.visit_bool(value),
            Self::Number(Number::Int(value)) => visitor.visit_i64(value),
            Self::Number(Number::Uint(value)) => visitor.visit_u64(value),
            Self::Number(Number::Float(value)) => visitor.visit_f64(value),
            Self::String(value) => visitor.visit_string(value),
            Self::List(list) => visitor.visit_seq(OwnedSeqAccess { iter: list.into_iter() }),
            Self::Map(map) => visitor.visit_map(OwnedMapAccess {
                iter: map.into_iter(),
                pending: None,
            }),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Self::Null => visitor.visit_none(),
            other => visitor.visit_some(other),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self {
            Self::String(variant) => visitor.visit_enum(OwnedEnumAccess { variant, value: None }),
            Self::Map(map) => {
                if map.len() != 1 {
                    return Err(Error::serde(format!(
                        "expected single-entry map for enum variant, found {} entries",
                        map.len()
                    )));
                }
                let Some((variant, value)) = map.into_iter().next() else {
                    return Err(Error::serde("expected single-entry map for enum variant"));
                };
                visitor.visit_enum(OwnedEnumAccess {
                    variant,
                    value: Some(value),
                })
            }
            _ => Err(Error::serde("expected string or single-entry map for enum")),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier
    }
}

struct OwnedSeqAccess {
    iter: std::vec::IntoIter<Value>,
}

impl<'de> SeqAccess<'de> for OwnedSeqAccess {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error> {
        self.iter.next().map(|value| seed.deserialize(value)).transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct OwnedMapAccess {
    iter: <Map as IntoIterator>::IntoIter,
    pending: Option<Value>,
}

impl<'de> MapAccess<'de> for OwnedMapAccess {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error> {
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some(value);
        seed.deserialize(Value::String(key)).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
        let value = self
            .pending
            .take()
            .ok_or_else(|| Error::serde("map value deserialized before key"))?;
        seed.deserialize(value)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct OwnedEnumAccess {
    variant: String,
    value: Option<Value>,
}

impl<'de> EnumAccess<'de> for OwnedEnumAccess {
    type Error = Error;
    type Variant = OwnedVariantAccess;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error> {
        let variant = seed.deserialize(Value::String(self.variant))?;
        Ok((variant, OwnedVariantAccess { value: self.value }))
    }
}

struct OwnedVariantAccess {
    value: Option<Value>,
}

impl<'de> VariantAccess<'de> for OwnedVariantAccess {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.value {
            None | Some(Value::Null) => Ok(()),
            Some(_) => Err(Error::serde("expected unit variant without payload")),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected payload for newtype variant"))?;
        seed.deserialize(value)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected list payload for tuple variant"))?;
        Deserializer::deserialize_seq(value, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected map payload for struct variant"))?;
        Deserializer::deserialize_map(value, visitor)
    }
}

impl<'de> Deserializer<'de> for &'de Value {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Value::Null => visitor.visit_unit(),
            Value::Bool(value) => visitor.visit_bool(*value),
            Value::Number(Number::Int(value)) => visitor.visit_i64(*value),
            Value::Number(Number::Uint(value)) => visitor.visit_u64(*value),
            Value::Number(Number::Float(value)) => visitor.visit_f64(*value),
            Value::String(value) => visitor.visit_borrowed_str(value.as_str()),
            Value::List(list) => visitor.visit_seq(BorrowedSeqAccess { iter: list.iter() }),
            Value::Map(map) => visitor.visit_map(BorrowedMapAccess {
                iter: map.iter(),
                pending: None,
            }),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Value::Null => visitor.visit_none(),
            other => visitor.visit_some(other),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self {
            Value::String(variant) => visitor.visit_enum(BorrowedEnumAccess {
                variant: variant.as_str(),
                value: None,
            }),
            Value::Map(map) => {
                if map.len() != 1 {
                    return Err(Error::serde(format!(
                        "expected single-entry map for enum variant, found {} entries",
                        map.len()
                    )));
                }
                let Some((variant, value)) = map.iter().next() else {
                    return Err(Error::serde("expected single-entry map for enum variant"));
                };
                visitor.visit_enum(BorrowedEnumAccess {
                    variant: variant.as_str(),
                    value: Some(value),
                })
            }
            _ => Err(Error::serde("expected string or single-entry map for enum")),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier
    }
}

struct BorrowedSeqAccess<'de> {
    iter: std::slice::Iter<'de, Value>,
}

impl<'de> SeqAccess<'de> for BorrowedSeqAccess<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error> {
        self.iter.next().map(|value| seed.deserialize(value)).transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct BorrowedMapAccess<'de> {
    iter: indexmap::map::Iter<'de, String, Value>,
    pending: Option<&'de Value>,
}

impl<'de> MapAccess<'de> for BorrowedMapAccess<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error> {
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some(value);
        seed.deserialize(BorrowedStrDeserializer::<Error>::new(key.as_str()))
            .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
        let value = self
            .pending
            .take()
            .ok_or_else(|| Error::serde("map value deserialized before key"))?;
        seed.deserialize(value)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct BorrowedEnumAccess<'de> {
    variant: &'de str,
    value: Option<&'de Value>,
}

impl<'de> EnumAccess<'de> for BorrowedEnumAccess<'de> {
    type Error = Error;
    type Variant = BorrowedVariantAccess<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error> {
        let variant = seed.deserialize(BorrowedStrDeserializer::<Error>::new(self.variant))?;
        Ok((variant, BorrowedVariantAccess { value: self.value }))
    }
}

struct BorrowedVariantAccess<'de> {
    value: Option<&'de Value>,
}

impl<'de> VariantAccess<'de> for BorrowedVariantAccess<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.value {
            None | Some(Value::Null) => Ok(()),
            Some(_) => Err(Error::serde("expected unit variant without payload")),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected payload for newtype variant"))?;
        seed.deserialize(value)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected list payload for tuple variant"))?;
        Deserializer::deserialize_seq(value, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        let value = self
            .value
            .ok_or_else(|| Error::serde("expected map payload for struct variant"))?;
        Deserializer::deserialize_map(value, visitor)
    }
}
