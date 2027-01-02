use std::{collections::HashMap, fmt};

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaArguments {
    #[serde(default)]
    pub game: Vec<PistonMetaGenericArgument>,
    #[serde(default)]
    pub jvm: Vec<PistonMetaGenericArgument>,
}

#[derive(Debug, Clone)]
pub enum PistonMetaGenericArgument {
    Plain(String),
    Rule(PistonMetaRuleArgument),
}

impl Serialize for PistonMetaGenericArgument {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Plain(value) => value.serialize(serializer),
            Self::Rule(rule) => rule.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for PistonMetaGenericArgument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ArgumentVisitor;

        impl<'de> Visitor<'de> for ArgumentVisitor {
            type Value = PistonMetaGenericArgument;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or rule argument object")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(PistonMetaGenericArgument::Plain(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(PistonMetaGenericArgument::Plain(value))
            }

            fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                PistonMetaRuleArgument::deserialize(MapAccessDeserializer::new(map))
                    .map(PistonMetaGenericArgument::Rule)
            }
        }

        deserializer.deserialize_any(ArgumentVisitor)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaRuleArgument {
    pub rules: Vec<PistonMetaRuleArgumentRules>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<ContinuousArgument>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaRuleArgumentRules {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<HashMap<String, bool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<OperatingSystem>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OperatingSystem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ContinuousArgument {
    Single(String),
    Multi(Vec<String>),
}

impl Serialize for ContinuousArgument {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Single(value) => value.serialize(serializer),
            Self::Multi(values) => values.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ContinuousArgument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ContinuousArgumentVisitor;

        impl<'de> Visitor<'de> for ContinuousArgumentVisitor {
            type Value = ContinuousArgument;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or sequence of strings")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(ContinuousArgument::Single(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(ContinuousArgument::Single(value))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut values = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(item) = seq.next_element::<String>()? {
                    values.push(item);
                }
                Ok(ContinuousArgument::Multi(values))
            }
        }

        deserializer.deserialize_any(ContinuousArgumentVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_arguments_without_buffering() {
        let plain: PistonMetaGenericArgument = serde_json::from_str(r#""--demo""#).unwrap();
        assert!(matches!(plain, PistonMetaGenericArgument::Plain(ref s) if s == "--demo"));
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#""--demo""#);

        let rule: PistonMetaGenericArgument = serde_json::from_str(
            r#"{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":["-Xmx2G","-XX:+UseG1GC"]}"#,
        )
        .unwrap();
        assert!(matches!(
            rule,
            PistonMetaGenericArgument::Rule(PistonMetaRuleArgument {
                value: Some(ContinuousArgument::Multi(ref items)),
                ..
            }) if items.len() == 2
        ));

        let single: ContinuousArgument = serde_json::from_str(r#""-Dfoo=bar""#).unwrap();
        assert!(matches!(single, ContinuousArgument::Single(ref s) if s == "-Dfoo=bar"));
    }
}
