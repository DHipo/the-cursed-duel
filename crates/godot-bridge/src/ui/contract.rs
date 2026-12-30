//! Declarative node contract between Godot `.tscn` scenes and Rust UI components.

#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::Path;

use godot::classes::Node;
use godot::prelude::*;

/// One unique-named node a UI component expects inside its scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeSpec {
    pub name: &'static str,
    pub class: &'static str,
}

/// Looks up `spec` by `%UniqueName` under `owner`, logging one clear error if missing or mistyped.
#[must_use]
pub fn require_node<T>(owner: &Gd<Node>, spec: NodeSpec) -> Option<Gd<T>>
where
    T: Inherits<Node>,
{
    let path = format!("%{}", spec.name);
    match owner.try_get_node_as::<T>(&path) {
        Some(node) => Some(node),
        None => {
            godot_error!(
                "HUD scene contract: missing unique node %{} (expected {}) under {}",
                spec.name,
                spec.class,
                owner.get_name(),
            );
            None
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedNode {
    name: String,
    class: Option<String>,
    instance_ext_id: Option<String>,
    is_root: bool,
    unique_name_in_owner: bool,
}

#[cfg(test)]
#[derive(Debug, Default)]
struct ParsedScene {
    ext_resources: HashMap<String, String>,
    nodes: Vec<ParsedNode>,
}

#[cfg(test)]
fn parse_attr(header: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = header.find(&needle)? + needle.len();
    let rest = &header[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

#[cfg(test)]
fn parse_instance_id(header: &str) -> Option<String> {
    let needle = "instance=ExtResource(\"";
    let start = header.find(needle)? + needle.len();
    let rest = &header[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

#[cfg(test)]
fn parse_tscn(source: &str) -> ParsedScene {
    let mut scene = ParsedScene::default();
    let mut current_node: Option<usize> = None;

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_node = None;
            let inner = &line[1..line.len() - 1];
            if inner.starts_with("ext_resource ") {
                if let (Some(id), Some(path)) = (parse_attr(inner, "id"), parse_attr(inner, "path"))
                {
                    scene.ext_resources.insert(id, path);
                }
            } else if inner.starts_with("node ")
                && let Some(name) = parse_attr(inner, "name")
            {
                let class = parse_attr(inner, "type");
                let instance_ext_id = parse_instance_id(inner);
                let is_root = !inner.contains(" parent=");
                scene.nodes.push(ParsedNode {
                    name,
                    class,
                    instance_ext_id,
                    is_root,
                    unique_name_in_owner: false,
                });
                current_node = Some(scene.nodes.len() - 1);
            }
            continue;
        }
        if let Some(idx) = current_node
            && let Some(rest) = line.strip_prefix("unique_name_in_owner")
            && rest.trim_start().starts_with('=')
            && rest.trim_start().trim_start_matches('=').trim() == "true"
        {
            scene.nodes[idx].unique_name_in_owner = true;
        }
    }

    scene
}

#[cfg(test)]
fn root_class_of_scene(godot_root: &Path, res_path: &str) -> Result<String, String> {
    let rel = res_path.strip_prefix("res://").unwrap_or(res_path);
    let full = godot_root.join(rel);
    let source = fs::read_to_string(&full)
        .map_err(|err| format!("failed to read {}: {err}", full.display()))?;
    let parsed = parse_tscn(&source);
    parsed
        .nodes
        .into_iter()
        .find(|n| n.is_root)
        .and_then(|n| n.class)
        .ok_or_else(|| format!("scene {res_path} has no typed root node"))
}

#[cfg(test)]
pub fn verify_scene_source(
    scene_label: &str,
    source: &str,
    resolve_instanced_class: &dyn Fn(&str) -> Result<String, String>,
    expected: &[NodeSpec],
) -> Result<(), Vec<String>> {
    let parsed = parse_tscn(source);
    let mut errors = Vec::new();

    for spec in expected {
        let matches: Vec<&ParsedNode> = parsed
            .nodes
            .iter()
            .filter(|n| n.name == spec.name)
            .collect();
        if matches.is_empty() {
            errors.push(format!(
                "{scene_label}: missing node '%{}' (expected {})",
                spec.name, spec.class
            ));
            continue;
        }
        if matches.len() > 1 {
            errors.push(format!(
                "{scene_label}: duplicate node name '{}'",
                spec.name
            ));
            continue;
        }
        let node = matches[0];
        if !node.unique_name_in_owner {
            errors.push(format!(
                "{scene_label}: node '{}' is missing unique_name_in_owner = true",
                spec.name
            ));
        }
        let actual_class = if let Some(class) = &node.class {
            Ok(class.clone())
        } else if let Some(ext_id) = &node.instance_ext_id {
            match parsed.ext_resources.get(ext_id) {
                Some(res_path) => resolve_instanced_class(res_path),
                None => Err(format!(
                    "{scene_label}: node '{}' references unknown ExtResource(\"{ext_id}\")",
                    spec.name
                )),
            }
        } else {
            Err(format!(
                "{scene_label}: node '{}' has neither type nor instance",
                spec.name
            ))
        };

        match actual_class {
            Ok(class) if class == spec.class => {}
            Ok(class) => errors.push(format!(
                "{scene_label}: node '%{}' has class '{}', expected '{}'",
                spec.name, class, spec.class
            )),
            Err(err) => errors.push(err),
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
pub fn verify_scene_file(
    godot_root: &Path,
    scene_rel_path: &str,
    expected: &[NodeSpec],
) -> Result<(), Vec<String>> {
    let full = godot_root.join(scene_rel_path);
    let source = match fs::read_to_string(&full) {
        Ok(s) => s,
        Err(err) => {
            return Err(vec![format!("failed to read {}: {err}", full.display())]);
        }
    };
    verify_scene_source(
        scene_rel_path,
        &source,
        &|res_path| root_class_of_scene(godot_root, res_path),
        expected,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SCENE: &str = r#"[gd_scene load_steps=2 format=3]

[ext_resource type="PackedScene" path="res://ui/fighter_panel.tscn" id="1_panel"]

[node name="FightHud" type="CanvasLayer"]

[node name="P1Panel" parent="." instance=ExtResource("1_panel")]
unique_name_in_owner = true

[node name="ClockLabel" type="Label" parent="."]
unique_name_in_owner = true
text = "99"

[node name="PlainNode" type="Label" parent="."]
"#;

    #[test]
    fn valid_scene_passes_contract_including_instanced_subscene() {
        let specs = [
            NodeSpec {
                name: "P1Panel",
                class: "VBoxContainer",
            },
            NodeSpec {
                name: "ClockLabel",
                class: "Label",
            },
        ];
        let res = verify_scene_source(
            "sample.tscn",
            SAMPLE_SCENE,
            &|path| {
                assert_eq!(path, "res://ui/fighter_panel.tscn");
                Ok("VBoxContainer".to_owned())
            },
            &specs,
        );
        assert_eq!(res, Ok(()));
    }

    #[test]
    fn renamed_or_missing_node_fails_contract() {
        let renamed = SAMPLE_SCENE.replace("ClockLabel", "TimerLabel");
        let specs = [NodeSpec {
            name: "ClockLabel",
            class: "Label",
        }];
        let err = verify_scene_source("sample.tscn", &renamed, &|_| Ok(String::new()), &specs)
            .err()
            .unwrap_or_default();
        assert_eq!(err.len(), 1);
        assert!(
            err[0].contains("missing node '%ClockLabel'"),
            "got: {:?}",
            err
        );
    }

    #[test]
    fn node_without_unique_name_in_owner_fails_contract() {
        let specs = [NodeSpec {
            name: "PlainNode",
            class: "Label",
        }];
        let err = verify_scene_source("sample.tscn", SAMPLE_SCENE, &|_| Ok(String::new()), &specs)
            .err()
            .unwrap_or_default();
        assert_eq!(err.len(), 1);
        assert!(
            err[0].contains("unique_name_in_owner = true"),
            "got: {:?}",
            err
        );
    }

    #[test]
    fn node_with_wrong_class_fails_contract() {
        let specs = [NodeSpec {
            name: "ClockLabel",
            class: "ProgressBar",
        }];
        let err = verify_scene_source("sample.tscn", SAMPLE_SCENE, &|_| Ok(String::new()), &specs)
            .err()
            .unwrap_or_default();
        assert_eq!(err.len(), 1);
        assert!(
            err[0].contains("has class 'Label', expected 'ProgressBar'"),
            "got: {:?}",
            err
        );
    }
}
