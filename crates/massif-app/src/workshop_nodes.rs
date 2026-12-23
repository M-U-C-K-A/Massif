//! The nodes on a Workshop card: a few of a package's own, joined as in
//! the node editor, over the picture of the land they make. The index names
//! those of the official packages; Massif picks the others' from their graph.

use crate::terrain::shape::NodeShape;
use crate::terrain::sockets;
use crate::theme::{self, Palette};
use egui::{Align2, FontId, Pos2, Rect, Shape, Stroke, pos2, vec2};
use massif_packages::index::CardNode;
use massif_terrain::model::{Graph, Node, Source};
use massif_terrain::registry::{Family, PortKind};
use std::collections::BTreeMap;

/// The names on the nodes' heads: every family's colour is light enough.
const INK: egui::Color32 = egui::Color32::from_gray(18);

/// The most a card has room for.
pub const MOST: usize = 4;

/// The nodes of `graph` that say best what it makes, each feeding the next.
/// A graph of one composite and its output is opened: its inside says more.
pub fn of_graph(graph: &Graph) -> Vec<CardNode> {
    let top = chain(graph, &graph.nodes);
    if top.len() >= 3 {
        return top;
    }
    graph.components.values().map(|c| chain(graph, &c.nodes)).max_by_key(|c| c.len()).filter(|c| c.len() > top.len()).unwrap_or(top)
}

/// How much a node says of what a graph makes.
fn weight(node: &Node, shape: &NodeShape) -> f32 {
    match shape.family {
        _ if shape.is_composite() => 5.0,
        Family::Shape | Family::Simulate | Family::Volume => 4.0,
        Family::Color | Family::Climate => 3.0,
        Family::Output => 2.5,
        Family::Geometry | Family::Primitive => 2.0,
        _ if node.kind.starts_with("pattern.constant") => 0.0,
        Family::Mask | Family::Combine => 1.0,
        _ => 0.5,
    }
}

fn chain(doc: &Graph, nodes: &BTreeMap<String, Node>) -> Vec<CardNode> {
    let shapes: BTreeMap<&str, NodeShape> = nodes.iter().filter_map(|(id, n)| Some((id.as_str(), NodeShape::of_kind(doc, &n.kind)?))).collect();
    // Every way back from a node, link by link, the best kept.
    fn back<'a>(nodes: &'a BTreeMap<String, Node>, shapes: &BTreeMap<&'a str, NodeShape>, way: &mut Vec<(&'a str, Option<PortKind>)>, score: f32, best: &mut (f32, Vec<(&'a str, Option<PortKind>)>)) {
        if score > best.0 {
            *best = (score, way.clone());
        }
        if way.len() == MOST {
            return;
        }
        let Some(node) = nodes.get(way[way.len() - 1].0) else { return };
        // The land's own way first: its height, then the rest by name.
        let land = node.inputs.get("height");
        for from in land.into_iter().chain(node.inputs.iter().filter(|(k, _)| *k != "height").map(|(_, v)| v)) {
            let s = Source::parse(from);
            let Some((id, shape)) = shapes.get_key_value(s.node) else { continue };
            if way.iter().any(|(w, _)| w == id) {
                continue;
            }
            let port = s.output.and_then(|o| shape.output(o)).unwrap_or(0);
            // Twice the same node says no more than once.
            let again = way.iter().any(|(w, _)| shapes[w].label == shape.label);
            way.push((*id, shape.outputs.get(port).map(|o| o.kind)));
            back(nodes, shapes, way, score + if again { -1.0 } else { weight(&nodes[*id], shape) }, best);
            way.pop();
        }
    }
    let mut best = (0.0, Vec::new());
    for (id, shape) in &shapes {
        back(nodes, &shapes, &mut vec![(*id, None)], weight(&nodes[*id], shape), &mut best);
    }
    best.1.iter().rev().map(|(id, out)| CardNode {
        name: nodes[*id].name.clone().unwrap_or_else(|| shapes[id].label.clone()),
        family: format!("{:?}", shapes[id].family).to_lowercase(),
        wire: out.map(|k| k.id().to_owned()),
    }).collect()
}

/// `nodes` along the foot of `rect`, in the look of the editor.
pub fn paint(p: &egui::Painter, rect: Rect, nodes: &[CardNode], pal: &Palette) {
    let nodes = &nodes[..nodes.len().min(MOST)];
    if nodes.is_empty() {
        return;
    }
    let room = rect.width();
    let mut z = (room / 268.0).clamp(0.85, 1.7);
    let family = |n: &CardNode| Family::ALL.into_iter().find(|f| format!("{f:?}").eq_ignore_ascii_case(&n.family)).unwrap_or(Family::Shape);
    let sizes = |z: f32| nodes.iter().map(|n| p.layout_no_wrap(n.name.clone(), FontId::proportional(12.0 * z), INK)).map(|g| (g.size().x + 33.0 * z, g)).collect::<Vec<_>>();
    let mut all = sizes(z);
    let edge = 10.0 * z;
    let wide = |all: &[(f32, std::sync::Arc<egui::Galley>)]| all.iter().map(|a| a.0).sum::<f32>();
    // Side by side when they fit, else on two rows, one over the other's gap.
    let rows = wide(&all) + 14.0 * z * (nodes.len() - 1) as f32 > room - 2.0 * edge;
    let pair = |all: &[(f32, std::sync::Arc<egui::Galley>)]| (0..2).map(|r| all.iter().skip(r).step_by(2).map(|a| a.0 + 14.0 * z).sum::<f32>()).fold(0.0, f32::max);
    if rows && pair(&all) > room - 2.0 * edge {
        z *= ((room - 2.0 * edge) / pair(&all)).max(0.7);
        all = sizes(z);
    }
    // A head in the family's colour, and the row of its sockets under it.
    let (head, high) = (21.0 * z, 36.0 * z);
    let drop = if rows { high + 9.0 * z } else { 14.0 * z };
    let last = all.last().map_or(0.0, |a| a.0);
    let gap = if rows { 0.0 } else { (room - 2.0 * edge - wide(&all)) / (nodes.len().max(2) - 1) as f32 };
    let mut x = rect.left() + edge;
    let mut places: Vec<Rect> = all.iter().enumerate().map(|(k, (w, _))| {
        let left = if rows { rect.left() + edge + (room - 2.0 * edge - last) * k as f32 / (nodes.len() - 1).max(1) as f32 } else { x };
        x += w + gap;
        let y = rect.bottom() - edge - high - if k % 2 == 0 { drop } else { 0.0 };
        Rect::from_min_size(pos2(left.min(rect.right() - edge - w), y), vec2(*w, high))
    }).collect();
    // None over its neighbour of the same row.
    if rows {
        for k in (0..places.len().saturating_sub(2)).rev() {
            let over = places[k].right() + 12.0 * z - places[k + 2].left();
            if over > 0.0 {
                places[k] = places[k].translate(vec2(-over.min(places[k].left() - rect.left() - 4.0 * z).max(0.0), 0.0));
            }
        }
    }
    let socket = |r: Rect, right: bool| -> Pos2 { pos2(if right { r.right() } else { r.left() }, r.top() + head + (high - head) * 0.5) };
    let kind = |n: &CardNode| n.wire.as_deref().and_then(PortKind::from_id);
    // The links under the nodes.
    for k in 0..nodes.len().saturating_sub(1) {
        let Some(carried) = kind(&nodes[k]) else { continue };
        let (a, b) = (socket(places[k], true), socket(places[k + 1], false));
        let pull = vec2(((b.x - a.x).abs() * 0.5).max(16.0 * z), 0.0);
        let line = |width: f32, c| Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke([a, a + pull, b - pull, b], false, egui::Color32::TRANSPARENT, Stroke::new(width, c)));
        p.add(line(4.5 * z, egui::Color32::from_black_alpha(120)));
        p.add(line(2.4 * z, sockets::color_on(carried, pal)));
    }
    for (k, (n, (_, g))) in nodes.iter().zip(&all).enumerate() {
        let r = places[k];
        let (f, round) = (family(n), (theme::TILE_RADIUS as f32 * z * 0.7) as u8);
        let colour = sockets::family(f);
        p.rect_filled(r.translate(vec2(0.0, 2.0 * z)), round, egui::Color32::from_black_alpha(90));
        p.rect_filled(r, round, if pal.dark { theme::mix(pal.panel, pal.text, 0.05) } else { pal.panel });
        let top = Rect::from_min_size(r.min, vec2(r.width(), head));
        p.rect_filled(top, egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, colour);
        if pal.high {
            p.rect_stroke(r, round, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        }
        let line = top.center().y;
        p.text(pos2(r.left() + 14.0 * z, line), Align2::CENTER_CENTER, theme::glyph(sockets::family_icon(f)), FontId::proportional(12.0 * z), INK);
        p.galley(pos2(r.left() + 24.0 * z, line - g.size().y / 2.0), g.clone(), INK);
        // What a row of the node says, too small to read there.
        let row = r.top() + head + (high - head) * 0.5;
        p.line_segment([pos2(r.left() + 14.0 * z, row), pos2(r.right() - 14.0 * z, row)], Stroke::new(2.0 * z, theme::mix(pal.panel, pal.text, 0.22)));
        if k > 0 && let Some(carried) = kind(&nodes[k - 1]) {
            sockets::draw(p, socket(r, false), 4.0 * z, carried, sockets::shape(carried), true, pal);
        }
        if let Some(carried) = kind(n) {
            sockets::draw(p, socket(r, true), 4.0 * z, carried, sockets::shape(carried), true, pal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card's nodes are the graph's own, each feeding the next; a graph
    /// that is one composite and its output is opened.
    #[test]
    fn a_card_shows_the_graphs_own_nodes() {
        let g = Graph::from_json(r#"{"nodes": {
            "land": {"type": "mountain.volcano"},
            "worn": {"type": "erosion.stream@3", "inputs": {"height": "land"}},
            "sat": {"type": "color.satmap", "inputs": {"height": "worn.height"}},
            "out": {"type": "output.map", "inputs": {"height": "worn.height", "albedo": "sat.color"}}
        }}"#).unwrap();
        let n = of_graph(&g);
        assert_eq!(n.iter().map(|n| n.family.as_str()).collect::<Vec<_>>(), ["shape", "simulate", "color", "output"]);
        assert_eq!(n.iter().map(|n| n.wire.as_deref()).collect::<Vec<_>>(), [Some("height"), Some("height"), Some("color"), None]);
        let g = Graph::from_json(r#"{"nodes": {
            "it": {"type": "project:it"},
            "out": {"type": "output.map", "inputs": {"height": "it.height"}}
        }, "components": {"project:it": {"label": "It", "outputs": [{"name": "height", "from": "c"}], "nodes": {
            "a": {"type": "mountain.volcano"},
            "b": {"type": "erosion.stream@3", "inputs": {"height": "a"}},
            "c": {"type": "erosion.micro@2", "inputs": {"height": "b.height"}}
        }}}}"#).unwrap();
        assert_eq!(of_graph(&g).len(), 3);
        assert!(of_graph(&Graph::from_json(r#"{"nodes": {}}"#).unwrap()).is_empty());
    }
}
