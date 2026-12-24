use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;
use mcrs_minecraft_worldgen_feature::feature_keys::PALE_MOSS_PATCH;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature, PlacedFeatureSet};
use std::collections::BTreeSet;

pub(crate) struct FeatureTemplates<'a> {
    loaded: &'a LoadedFeatures,
    placed: BTreeSet<&'a ResourceLocationBuf>,
    features: BTreeSet<&'a ResourceLocationBuf>,
    pub(crate) names: BTreeSet<ResourceLocationBuf>,
}

impl<'a> FeatureTemplates<'a> {
    pub(crate) fn new(loaded: &'a LoadedFeatures) -> Self {
        let mut reached = Self {
            loaded,
            placed: BTreeSet::new(),
            features: BTreeSet::new(),
            names: BTreeSet::new(),
        };
        reached.reach_named(&PALE_MOSS_PATCH.location().to_buf());
        reached
    }

    pub(crate) fn reach(&mut self, placed: &Holder<PlacedFeature>) {
        match placed {
            Holder::Reference(name) => self.reach_placed(name),
            Holder::Inline(placed) => self.reach_feature(&placed.feature),
        }
    }

    fn reach_placed(&mut self, name: &ResourceLocationBuf) {
        if let Some((name, placed)) = self.loaded.placed_features.get_key_value(name)
            && self.placed.insert(name)
        {
            self.reach_feature(&placed.feature);
        }
    }

    fn reach_feature(&mut self, feature: &Holder<Feature>) {
        match feature {
            Holder::Reference(name) => self.reach_named(name),
            Holder::Inline(feature) => self.visit(feature),
        }
    }

    fn reach_named(&mut self, name: &ResourceLocationBuf) {
        if let Some((name, feature)) = self.loaded.features.get_key_value(name)
            && self.features.insert(name)
        {
            self.visit(feature);
        }
    }

    fn visit(&mut self, feature: &Feature) {
        self.names.extend(feature.templates().cloned());
        feature.visit_placed_features(&mut |placed| self.reach(placed));
        if let Feature::Overlay { features }
        | Feature::Sequence { features }
        | Feature::SimpleRandomSelector { features } = feature
            && let PlacedFeatureSet::Tag(tag) = features
            && let Some(members) = self.loaded.placed_feature_tags.get(tag)
        {
            for member in members {
                self.reach_placed(member);
            }
        }
    }
}
