// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Portable software intentions, independent of onboard profile contents.
mod capture;
mod composition;
pub use composition::{ComposedKey, CompositionPreview};
mod json;
pub use glospace_protocol::{
    BreathingPreview, BuiltinPreview, PaletteEffect, PatternEffect, PatternPreview, ReactiveEffect,
    ReactivePreview, WaveEffect, WavePreview,
};
pub(crate) use json::parse_unique_json;
mod library;
mod migration;
mod plan;
mod schema;

pub(crate) use library::{export_new, starters};
pub use library::{parse_import, read_import};
pub(crate) use migration::migrate_config;
pub(crate) use plan::active_tuple_for_apply;
pub use plan::{
    apply_preset, apply_selected, preset_operations, preset_plan, preset_target_matches,
    validate_device, PresetPlan,
};
pub use schema::starters as performance_templates;
pub use schema::{
    Assignment, Color, KeyOverride, OuterEffect, OuterEffectSettings, OuterPalette,
    OuterPaletteSettings, Performance, PerformanceScope, Preset, PresetKind, PresetLighting,
    Trigger,
};

/// Reject ambiguous maps instead of silently keeping the last duplicate key.
pub(crate) fn unique_map<'de, D, K, V>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: serde::Deserialize<'de> + Ord,
    V: serde::Deserialize<'de>,
{
    struct Visitor<K, V>(std::marker::PhantomData<(K, V)>);
    impl<'de, K: serde::Deserialize<'de> + Ord, V: serde::Deserialize<'de>> serde::de::Visitor<'de>
        for Visitor<K, V>
    {
        type Value = std::collections::BTreeMap<K, V>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a map with unique keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut result = std::collections::BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if result.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("Duplicate map key"));
                }
            }
            Ok(result)
        }
    }
    deserializer.deserialize_map(Visitor(std::marker::PhantomData))
}

#[cfg(test)]
mod refinement_tests;
#[cfg(test)]
mod tests;
