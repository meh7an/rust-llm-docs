use anyhow::{Context, Result};
use rustdoc_types::{
    Crate, Function, GenericBound, Id, Item, ItemEnum, Path as RustdocPath, StructKind, Type,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use strsim::jaro_winkler;
use walkdir::WalkDir;

use crate::clipboard::ExtractedBundle;
use crate::model::{
    ApiAlias, ApiBundle, ApiEnum, ApiField, ApiFunction, ApiMethod, ApiParam, ApiSignature,
    ApiStruct, ApiTrait, ApiTraitMethod, ApiVariant, ExtractionMetadata, MiniAlias, MiniApiBundle,
    MiniEnum, MiniFunction, MiniStruct, MiniTrait, MissingSuggestion,
};

pub fn load_raw_crates(raw_dir: &Path) -> Result<Vec<Crate>> {
    let mut crates = Vec::new();

    for entry in WalkDir::new(raw_dir).min_depth(1).max_depth(1) {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }

        let content = fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let krate: Crate = serde_json::from_str(&content)
            .with_context(|| format!("failed to parse rustdoc JSON {}", path.display()))?;
        crates.push(krate);
    }

    Ok(crates)
}

pub fn build_full_bundle(crates: &[Crate]) -> ApiBundle {
    let mut bundle = ApiBundle::default();

    for krate in crates {
        let method_map = build_method_map(krate);

        for (id, item) in &krate.index {
            if !is_publicish(item) || !is_local(item) {
                continue;
            }

            let Some(name) = &item.name else {
                continue;
            };

            match &item.inner {
                ItemEnum::Function(function) => {
                    if is_method_id(id, &method_map) {
                        continue;
                    }

                    bundle.functions.push(ApiFunction {
                        kind: String::from("function"),
                        name: name.clone(),
                        full_path: item_full_path(krate, id).unwrap_or_else(|| name.clone()),
                        docs: item.docs.clone().unwrap_or_default(),
                        source: item_source(item),
                        signature: build_signature(function),
                    });
                }
                ItemEnum::Struct(struct_item) => {
                    let full_path = item_full_path(krate, id).unwrap_or_else(|| name.clone());
                    bundle.structs.push(ApiStruct {
                        kind: String::from("struct"),
                        name: name.clone(),
                        full_path: full_path.clone(),
                        docs: item.docs.clone().unwrap_or_default(),
                        source: item_source(item),
                        fields: build_struct_fields(krate, &struct_item.kind),
                        methods: build_methods_for_owner(krate, &method_map, &full_path),
                    });
                }
                ItemEnum::Enum(enum_item) => {
                    let full_path = item_full_path(krate, id).unwrap_or_else(|| name.clone());
                    bundle.enums.push(ApiEnum {
                        kind: String::from("enum"),
                        name: name.clone(),
                        full_path: full_path.clone(),
                        docs: item.docs.clone().unwrap_or_default(),
                        source: item_source(item),
                        variants: build_enum_variants(krate, enum_item.variants.as_slice()),
                        methods: build_methods_for_owner(krate, &method_map, &full_path),
                    });
                }
                ItemEnum::Trait(trait_item) => {
                    bundle.traits.push(ApiTrait {
                        kind: String::from("trait"),
                        name: name.clone(),
                        full_path: item_full_path(krate, id).unwrap_or_else(|| name.clone()),
                        docs: item.docs.clone().unwrap_or_default(),
                        source: item_source(item),
                        items: build_trait_items(krate, trait_item.items.as_slice()),
                    });
                }
                ItemEnum::TypeAlias(alias) => {
                    bundle.aliases.push(ApiAlias {
                        kind: String::from("alias"),
                        name: name.clone(),
                        full_path: item_full_path(krate, id).unwrap_or_else(|| name.clone()),
                        docs: item.docs.clone().unwrap_or_default(),
                        source: item_source(item),
                        ty: type_to_string(&alias.type_),
                    });
                }
                _ => {}
            }
        }
    }

    dedup_and_sort(&mut bundle);
    bundle
}

pub fn build_mini_bundle(full: &ApiBundle) -> MiniApiBundle {
    MiniApiBundle {
        functions: full
            .functions
            .iter()
            .map(|f| MiniFunction {
                kind: f.kind.clone(),
                full_path: f.full_path.clone(),
                docs: f.docs.clone(),
                signature: signature_to_string(&f.signature, &f.name),
            })
            .collect(),
        structs: full
            .structs
            .iter()
            .map(|s| MiniStruct {
                kind: s.kind.clone(),
                full_path: s.full_path.clone(),
                docs: s.docs.clone(),
                fields: s.fields.iter().map(|f| f.name.clone()).collect(),
            })
            .collect(),
        enums: full
            .enums
            .iter()
            .map(|e| MiniEnum {
                kind: e.kind.clone(),
                full_path: e.full_path.clone(),
                docs: e.docs.clone(),
                variants: e.variants.iter().map(|v| v.name.clone()).collect(),
            })
            .collect(),
        traits: full
            .traits
            .iter()
            .map(|t| MiniTrait {
                kind: t.kind.clone(),
                full_path: t.full_path.clone(),
                docs: t.docs.clone(),
                items: t.items.iter().map(|i| i.name.clone()).collect(),
            })
            .collect(),
        aliases: full
            .aliases
            .iter()
            .map(|a| MiniAlias {
                kind: a.kind.clone(),
                full_path: a.full_path.clone(),
                docs: a.docs.clone(),
                ty: a.ty.clone(),
            })
            .collect(),
    }
}

pub fn write_json_file<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    fs::write(path, json).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn build_method_map(krate: &Crate) -> HashMap<Id, String> {
    let mut map = HashMap::new();

    for item in krate.index.values() {
        let ItemEnum::Impl(impl_item) = &item.inner else {
            continue;
        };

        if impl_item.is_synthetic || impl_item.trait_.is_some() {
            continue;
        }

        let owner = type_to_string(&impl_item.for_);
        if owner == "?" {
            continue;
        }

        for method_id in &impl_item.items {
            map.insert(*method_id, owner.clone());
        }
    }

    map
}

fn build_struct_fields(krate: &Crate, kind: &StructKind) -> Vec<ApiField> {
    let mut fields = Vec::new();

    let field_ids: Vec<Id> = match kind {
        StructKind::Plain { fields, .. } => fields.clone(),
        StructKind::Tuple(fields) => fields.iter().flatten().copied().collect(),
        StructKind::Unit => Vec::new(),
    };

    for field_id in field_ids {
        let Some(field_item) = krate.index.get(&field_id) else {
            continue;
        };
        let Some(name) = &field_item.name else {
            continue;
        };
        let ItemEnum::StructField(ty) = &field_item.inner else {
            continue;
        };

        fields.push(ApiField {
            name: name.clone(),
            docs: field_item.docs.clone().unwrap_or_default(),
            visibility: format_visibility(field_item),
            ty: type_to_string(ty),
        });
    }

    fields.sort_by(|a, b| a.name.cmp(&b.name));
    fields
}

fn build_enum_variants(krate: &Crate, variant_ids: &[Id]) -> Vec<ApiVariant> {
    let mut variants = Vec::new();

    for variant_id in variant_ids {
        let Some(variant_item) = krate.index.get(variant_id) else {
            continue;
        };
        let Some(name) = &variant_item.name else {
            continue;
        };

        variants.push(ApiVariant {
            name: name.clone(),
            docs: variant_item.docs.clone().unwrap_or_default(),
        });
    }

    variants.sort_by(|a, b| a.name.cmp(&b.name));
    variants
}

fn build_trait_items(krate: &Crate, item_ids: &[Id]) -> Vec<ApiTraitMethod> {
    let mut items = Vec::new();

    for item_id in item_ids {
        let Some(item) = krate.index.get(item_id) else {
            continue;
        };
        let Some(name) = &item.name else {
            continue;
        };

        let ItemEnum::Function(function) = &item.inner else {
            continue;
        };

        items.push(ApiTraitMethod {
            name: name.clone(),
            docs: item.docs.clone().unwrap_or_default(),
            signature: build_signature(function),
        });
    }

    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

fn build_methods_for_owner(
    krate: &Crate,
    method_map: &HashMap<Id, String>,
    owner_full_path: &str,
) -> Vec<ApiMethod> {
    let owner_tail = owner_full_path
        .rsplit("::")
        .next()
        .unwrap_or(owner_full_path)
        .to_string();

    let mut methods = Vec::new();

    for (method_id, owner) in method_map {
        if owner != owner_full_path && owner != &owner_tail {
            continue;
        }

        let Some(item) = krate.index.get(method_id) else {
            continue;
        };
        let Some(name) = &item.name else {
            continue;
        };
        let ItemEnum::Function(function) = &item.inner else {
            continue;
        };

        methods.push(ApiMethod {
            name: name.clone(),
            full_path: format!("{}::{}", owner_full_path, name),
            docs: item.docs.clone().unwrap_or_default(),
            source: item_source(item),
            signature: build_signature(function),
        });
    }

    methods.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    methods
}

fn build_signature(function: &Function) -> ApiSignature {
    let inputs = function
        .sig
        .inputs
        .iter()
        .map(|(name, ty)| ApiParam {
            name: name.clone(),
            ty: type_to_string(ty),
        })
        .collect();

    ApiSignature {
        inputs,
        output: function
            .sig
            .output
            .as_ref()
            .map(type_to_string)
            .unwrap_or_else(|| String::from("()")),
        is_async: function.header.is_async,
        is_const: function.header.is_const,
        is_unsafe: function.header.is_unsafe,
    }
}

fn signature_to_string(sig: &ApiSignature, name: &str) -> String {
    let inputs = sig
        .inputs
        .iter()
        .map(|p| format!("{}: {}", p.name, p.ty))
        .collect::<Vec<_>>()
        .join(", ");

    format!("fn {}({}) -> {}", name, inputs, sig.output)
}

fn dedup_and_sort(bundle: &mut ApiBundle) {
    dedup_by_full_path_functions(&mut bundle.functions);
    dedup_by_full_path_structs(&mut bundle.structs);
    dedup_by_full_path_enums(&mut bundle.enums);
    dedup_by_full_path_traits(&mut bundle.traits);
    dedup_by_full_path_aliases(&mut bundle.aliases);

    bundle
        .functions
        .sort_by(|a, b| a.full_path.cmp(&b.full_path));
    bundle.structs.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    bundle.enums.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    bundle.traits.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    bundle.aliases.sort_by(|a, b| a.full_path.cmp(&b.full_path));
}

fn dedup_by_full_path_functions(items: &mut Vec<ApiFunction>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.full_path.clone()));
}

fn dedup_by_full_path_structs(items: &mut Vec<ApiStruct>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.full_path.clone()));
}

fn dedup_by_full_path_enums(items: &mut Vec<ApiEnum>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.full_path.clone()));
}

fn dedup_by_full_path_traits(items: &mut Vec<ApiTrait>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.full_path.clone()));
}

fn dedup_by_full_path_aliases(items: &mut Vec<ApiAlias>) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.full_path.clone()));
}

fn item_full_path(krate: &Crate, id: &Id) -> Option<String> {
    krate.paths.get(id).map(|summary| summary.path.join("::"))
}

fn is_method_id(id: &Id, method_map: &HashMap<Id, String>) -> bool {
    method_map.contains_key(id)
}

fn is_publicish(item: &Item) -> bool {
    matches!(
        item.visibility,
        rustdoc_types::Visibility::Public | rustdoc_types::Visibility::Default
    )
}

fn is_local(item: &Item) -> bool {
    match &item.span {
        Some(span) => !span
            .filename
            .to_string_lossy()
            .contains("/.cargo/registry/"),
        None => true,
    }
}

fn item_source(item: &Item) -> String {
    item.span
        .as_ref()
        .map(|span| span.filename.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn format_visibility(item: &Item) -> String {
    match item.visibility {
        rustdoc_types::Visibility::Public => String::from("public"),
        rustdoc_types::Visibility::Default => String::from("default"),
        rustdoc_types::Visibility::Crate => String::from("crate"),
        rustdoc_types::Visibility::Restricted { .. } => String::from("restricted"),
    }
}

fn type_to_string(ty: &Type) -> String {
    match ty {
        Type::ResolvedPath(path) => format_resolved_path(path),
        Type::Generic(name) => name.clone(),
        Type::Primitive(name) => name.clone(),
        Type::Pat { .. } => String::from("_"),
        Type::BorrowedRef {
            lifetime: _,
            is_mutable,
            type_,
        } => {
            let prefix = if *is_mutable { "&mut " } else { "&" };
            format!("{}{}", prefix, type_to_string(type_))
        }
        Type::Tuple(types) => {
            let joined = types
                .iter()
                .map(type_to_string)
                .collect::<Vec<_>>()
                .join(", ");
            format!("({})", joined)
        }
        Type::Slice(inner) => format!("[{}]", type_to_string(inner)),
        Type::Array { type_, len } => format!("[{}; {}]", type_to_string(type_), len),
        Type::RawPointer { is_mutable, type_ } => {
            let prefix = if *is_mutable { "*mut " } else { "*const " };
            format!("{}{}", prefix, type_to_string(type_))
        }
        Type::DynTrait(dyn_trait) => {
            let names = dyn_trait
                .traits
                .iter()
                .map(|p| p.trait_.path.clone())
                .collect::<Vec<_>>()
                .join(" + ");
            format!("dyn {}", names)
        }
        Type::ImplTrait(bounds) => {
            let names = bounds
                .iter()
                .filter_map(|b| match b {
                    GenericBound::TraitBound { trait_, .. } => Some(trait_.path.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" + ");
            if names.is_empty() {
                String::from("impl ?")
            } else {
                format!("impl {}", names)
            }
        }
        Type::QualifiedPath {
            name,
            args: _,
            self_type,
            trait_,
        } => {
            let trait_part = trait_
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| String::from("?"));
            format!(
                "<{} as {}>::{}",
                type_to_string(self_type),
                trait_part,
                name
            )
        }
        Type::FunctionPointer(fp) => {
            let inputs = fp
                .sig
                .inputs
                .iter()
                .map(|(_, ty)| type_to_string(ty))
                .collect::<Vec<_>>()
                .join(", ");
            let output = fp
                .sig
                .output
                .as_ref()
                .map(type_to_string)
                .unwrap_or_else(|| String::from("()"));
            format!("fn({}) -> {}", inputs, output)
        }
        Type::Infer => String::from("_"),
    }
}

fn format_resolved_path(path: &RustdocPath) -> String {
    path.path.clone()
}

pub fn load_full_bundle(path: &Path) -> Result<ApiBundle> {
    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let bundle: ApiBundle = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(bundle)
}

pub fn all_full_paths(full: &ApiBundle) -> Vec<String> {
    let mut out = Vec::new();
    out.extend(full.functions.iter().map(|x| x.full_path.clone()));
    out.extend(full.structs.iter().map(|x| x.full_path.clone()));
    out.extend(full.enums.iter().map(|x| x.full_path.clone()));
    out.extend(full.traits.iter().map(|x| x.full_path.clone()));
    out.extend(full.aliases.iter().map(|x| x.full_path.clone()));
    out.sort();
    out.dedup();
    out
}

pub fn extract_requested_items_smart(
    full: &ApiBundle,
    requested: &[String],
    prefix_mode: bool,
    include_related: bool,
) -> ExtractedBundle {
    let mut out = ExtractedBundle::default();

    for key in requested {
        let matched_before = count_matches(&out);

        if prefix_mode {
            extract_by_prefix(full, key, &mut out);
        } else {
            extract_exact(full, key, &mut out);
        }

        let matched_after = count_matches(&out);
        if matched_after == matched_before {
            out.missing.push(key.clone());
        }
    }

    dedup_extracted(&mut out);

    if include_related {
        expand_related_items(full, &mut out);
        dedup_extracted(&mut out);
    }

    let universe = all_full_paths(full);
    out.suggestions = out
        .missing
        .iter()
        .map(|missing| MissingSuggestion {
            requested: missing.clone(),
            suggestions: suggest_paths(&universe, missing, 5),
        })
        .collect();

    out.meta = ExtractionMetadata {
        requested_count: requested.len(),
        matched_count: count_matches(&out),
        missing_count: out.missing.len(),
        prefix_mode,
        include_related,
    };

    out
}

fn extract_exact(full: &ApiBundle, key: &str, out: &mut ExtractedBundle) {
    if let Some(item) = full.functions.iter().find(|x| x.full_path == key) {
        out.functions.push(item.clone());
    }
    if let Some(item) = full.structs.iter().find(|x| x.full_path == key) {
        out.structs.push(item.clone());
    }
    if let Some(item) = full.enums.iter().find(|x| x.full_path == key) {
        out.enums.push(item.clone());
    }
    if let Some(item) = full.traits.iter().find(|x| x.full_path == key) {
        out.traits.push(item.clone());
    }
    if let Some(item) = full.aliases.iter().find(|x| x.full_path == key) {
        out.aliases.push(item.clone());
    }
}

fn extract_by_prefix(full: &ApiBundle, prefix: &str, out: &mut ExtractedBundle) {
    out.functions.extend(
        full.functions
            .iter()
            .filter(|x| x.full_path.starts_with(prefix))
            .cloned(),
    );
    out.structs.extend(
        full.structs
            .iter()
            .filter(|x| x.full_path.starts_with(prefix))
            .cloned(),
    );
    out.enums.extend(
        full.enums
            .iter()
            .filter(|x| x.full_path.starts_with(prefix))
            .cloned(),
    );
    out.traits.extend(
        full.traits
            .iter()
            .filter(|x| x.full_path.starts_with(prefix))
            .cloned(),
    );
    out.aliases.extend(
        full.aliases
            .iter()
            .filter(|x| x.full_path.starts_with(prefix))
            .cloned(),
    );
}

fn expand_related_items(full: &ApiBundle, out: &mut ExtractedBundle) {
    let struct_paths = out
        .structs
        .iter()
        .map(|x| x.full_path.clone())
        .collect::<Vec<_>>();
    let enum_paths = out
        .enums
        .iter()
        .map(|x| x.full_path.clone())
        .collect::<Vec<_>>();

    for f in &full.functions {
        for owner in struct_paths.iter().chain(enum_paths.iter()) {
            if f.full_path.starts_with(&(owner.clone() + "::")) {
                out.functions.push(f.clone());
            }
        }
    }

    for s in &full.structs {
        for field in &s.fields {
            let ty = field.ty.as_str();
            if let Some(target) = full.structs.iter().find(|x| x.full_path == ty) {
                out.structs.push(target.clone());
            }
            if let Some(target) = full.enums.iter().find(|x| x.full_path == ty) {
                out.enums.push(target.clone());
            }
            if let Some(target) = full.aliases.iter().find(|x| x.full_path == ty) {
                out.aliases.push(target.clone());
            }
        }
    }
}

fn suggest_paths(universe: &[String], needle: &str, limit: usize) -> Vec<String> {
    let mut scored = universe
        .iter()
        .map(|candidate| {
            let score = if candidate.contains(needle) || needle.contains(candidate) {
                1.0
            } else {
                jaro_winkler(candidate, needle)
            };
            (candidate.clone(), score)
        })
        .filter(|(_, score)| *score >= 0.72)
        .collect::<Vec<_>>();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(x, _)| x).collect()
}

fn count_matches(out: &ExtractedBundle) -> usize {
    out.functions.len() + out.structs.len() + out.enums.len() + out.traits.len() + out.aliases.len()
}

fn dedup_extracted(out: &mut ExtractedBundle) {
    let mut seen = std::collections::HashSet::new();
    out.functions
        .retain(|x| seen.insert(("function", x.full_path.clone())));

    let mut seen = std::collections::HashSet::new();
    out.structs
        .retain(|x| seen.insert(("struct", x.full_path.clone())));

    let mut seen = std::collections::HashSet::new();
    out.enums
        .retain(|x| seen.insert(("enum", x.full_path.clone())));

    let mut seen = std::collections::HashSet::new();
    out.traits
        .retain(|x| seen.insert(("trait", x.full_path.clone())));

    let mut seen = std::collections::HashSet::new();
    out.aliases
        .retain(|x| seen.insert(("alias", x.full_path.clone())));

    out.missing.sort();
    out.missing.dedup();
}
