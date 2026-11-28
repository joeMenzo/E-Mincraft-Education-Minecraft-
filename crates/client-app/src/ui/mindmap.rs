//! Deterministic Radial Mind Map Renderer (`PRD §10.6`, `FR-601–604`).
//! Center = grass block; branch nodes = themed procedural blocks; hanging wooden signs;
//! chain/rope edges with arrowheads & plaques; pan/zoom `0.5x–2.0x`; click node -> purple mini card -> popup.
//! NEVER renders on `MindMapPayload::Skipped` (FR-602/603).

use crate::state::ThemeStore;
use crate::ui::primitives::{McButton, McButtonVariant, McTooltip};
use emc_core::{MindMapEdge, MindMapNode, MindMapNodeStyle, MindMapPayload, AI_DISCLOSURE_TEXT};
use emc_engine::{play_global_sound, ProceduralAtlas, SoundCue, TextureLayer, CORE_COLORS};
use leptos::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub struct PositionedNode {
    pub node: MindMapNode,
    pub x: f32,
    pub y: f32,
    pub depth: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadialLayout {
    pub width: f32,
    pub height: f32,
    pub nodes: Vec<PositionedNode>,
    pub edges: Vec<MindMapEdge>,
}

/// Pure-Rust deterministic radial BFS tree layout (`depth <= 3`, sorted by `(parent_angle, id)`).
pub fn compute_radial_layout(
    center_id: &str,
    nodes: &[MindMapNode],
    edges: &[MindMapEdge],
    width: f32,
    height: f32,
) -> RadialLayout {
    let cx = width * 0.5;
    let cy = height * 0.5;
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        adj.entry(e.from.as_str()).or_default().push(e.to.as_str());
        adj.entry(e.to.as_str()).or_default().push(e.from.as_str());
    }
    for v in adj.values_mut() {
        v.sort_unstable();
        v.dedup();
    }

    let mut depth_map: HashMap<&str, u8> = HashMap::new();
    let mut parent_map: HashMap<&str, &str> = HashMap::new();
    let mut visited: HashSet<&str> = HashSet::new();
    let mut q: VecDeque<&str> = VecDeque::new();

    depth_map.insert(center_id, 0);
    visited.insert(center_id);
    q.push_back(center_id);

    while let Some(curr) = q.pop_front() {
        let d = *depth_map.get(curr).unwrap_or(&0);
        if d >= 3 {
            continue;
        }
        if let Some(nbrs) = adj.get(curr) {
            for &n in nbrs {
                if !visited.contains(n) {
                    visited.insert(n);
                    depth_map.insert(n, d + 1);
                    parent_map.insert(n, curr);
                    q.push_back(n);
                }
            }
        }
    }

    // Group nodes by ring depth (0..=3)
    let mut rings: [Vec<&MindMapNode>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for node in nodes {
        let d = (*depth_map.get(node.id.as_str()).unwrap_or(&1)).min(3) as usize;
        rings[d].push(node);
    }

    let mut angles: HashMap<&str, f32> = HashMap::new();
    let mut positioned = Vec::with_capacity(nodes.len());

    // Ring 0 (center)
    for node in &rings[0] {
        angles.insert(node.id.as_str(), 0.0);
        positioned.push(PositionedNode {
            node: (*node).clone(),
            x: cx,
            y: cy,
            depth: 0,
        });
    }

    let max_radius = (width.min(height) * 0.42).max(96.0);
    let ring_radii = [0.0, max_radius * 0.48, max_radius * 0.82, max_radius];

    for d in 1..=3 {
        let mut ring = rings[d].clone();
        // Deterministic ordering by (parent_angle, node.id)
        ring.sort_by(|a, b| {
            let pa = parent_map
                .get(a.id.as_str())
                .and_then(|p| angles.get(p))
                .copied()
                .unwrap_or(0.0);
            let pb = parent_map
                .get(b.id.as_str())
                .and_then(|p| angles.get(p))
                .copied()
                .unwrap_or(0.0);
            pa.total_cmp(&pb).then_with(|| a.id.cmp(&b.id))
        });

        let count = ring.len().max(1);
        let r = ring_radii[d];
        let phase = if d % 2 == 0 { 0.35 } else { -0.25 };
        for (i, node) in ring.into_iter().enumerate() {
            let angle = (i as f32) * std::f32::consts::TAU / (count as f32) + phase;
            angles.insert(node.id.as_str(), angle);
            positioned.push(PositionedNode {
                node: node.clone(),
                x: cx + angle.cos() * r * 1.25,
                y: cy + angle.sin() * r * 0.85,
                depth: d as u8,
            });
        }
    }

    RadialLayout {
        width,
        height,
        nodes: positioned,
        edges: edges.to_vec(),
    }
}

fn style_to_layer(style: MindMapNodeStyle, is_center: bool) -> TextureLayer {
    if is_center {
        return TextureLayer::GrassSide;
    }
    match style {
        MindMapNodeStyle::GrassBlock => TextureLayer::GrassSide,
        MindMapNodeStyle::KnowledgeOre => TextureLayer::KnowledgeOre,
        MindMapNodeStyle::Crystal => TextureLayer::InsightCrystal,
        MindMapNodeStyle::Plinth => TextureLayer::FormulaPlinth,
        MindMapNodeStyle::Sign => TextureLayer::Sign,
        MindMapNodeStyle::Book => TextureLayer::LoreBookshelf,
    }
}

/// Builds a standalone SVG string for both live display and pure-Rust `resvg` PNG export (`ADR-F03`).
pub fn build_mindmap_svg(
    layout: &RadialLayout,
    atlas: &ProceduralAtlas,
    cb_enabled: bool,
    include_disclosure: bool,
) -> String {
    let pos_by_id: HashMap<&str, (f32, f32)> = layout
        .nodes
        .iter()
        .map(|n| (n.node.id.as_str(), (n.x, n.y)))
        .collect();

    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">
        <rect width="{w}" height="{h}" fill="#1B1924"/>"##,
        w = layout.width as u32,
        h = layout.height as u32
    );

    // 1. Chain/rope edges + directional arrowheads + edge plaques
    for edge in &layout.edges {
        let (Some(&(x1, y1)), Some(&(x2, y2))) = (
            pos_by_id.get(edge.from.as_str()),
            pos_by_id.get(edge.to.as_str()),
        ) else {
            continue;
        };
        let dash = if edge.loops_back { "4 4" } else { "6 4" };
        let stroke = if edge.loops_back {
            CORE_COLORS.amethyst
        } else {
            CORE_COLORS.diamond_cyan
        };
        let mx = (x1 + x2) * 0.5;
        let my = (y1 + y2) * 0.5;
        let dx = x2 - x1;
        let dy = y2 - y1;
        let angle = dy.atan2(dx).to_degrees();

        out.push_str(&format!(
            r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke}" stroke-width="2.5" stroke-dasharray="{dash}"/>"#
        ));
        out.push_str(&format!(
            r#"<polygon points="{mx:.1},{my:.1} {ax:.1},{ay:.1} {bx:.1},{by:.1}" fill="{stroke}" transform="rotate({angle:.1} {mx:.1} {my:.1})"/>"#,
            ax = mx - 7.0,
            ay = my - 4.0,
            bx = mx - 7.0,
            by = my + 4.0,
        ));

        let label = if edge.loops_back {
            format!("{} (loops back)", edge.label)
        } else {
            edge.label.clone()
        };
        let pw = (label.len() as f32 * 6.4 + 14.0).clamp(44.0, 150.0);
        out.push_str(&format!(
            r##"<rect x="{px:.1}" y="{py:.1}" width="{pw:.1}" height="18" fill="#14121A" stroke="#000000" stroke-width="1.5"/>
               <text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" font-family="Atkinson Hyperlegible, sans-serif" font-size="10.5" font-weight="700" fill="#EDEAF4">{lbl}</text>"##,
            px = mx - pw * 0.5,
            py = my - 9.0,
            ty = my + 3.5,
            lbl = escape_xml(&label),
        ));
    }

    // 2. Nodes: procedural block + hanging wooden sign label
    for pn in &layout.nodes {
        let is_center = pn.depth == 0;
        let sz = if is_center { 46.0 } else { 36.0 };
        let bx = pn.x - sz * 0.5;
        let by = pn.y - sz * 0.5;
        let layer = style_to_layer(pn.node.style, is_center);
        let inner_svg = atlas.block_svg_markup(layer, cb_enabled, 0, false);

        out.push_str(&format!(
            r##"<g class="mc-mm-node" data-node-id="{id}">
                <rect x="{ox:.1}" y="{oy:.1}" width="{ow:.1}" height="{oh:.1}" fill="#000000"/>
                <svg x="{bx:.1}" y="{by:.1}" width="{sz:.1}" height="{sz:.1}" viewBox="0 0 16 16">{inner}</svg>"##,
            id = escape_xml(&pn.node.id),
            ox = bx - 2.0,
            oy = by - 2.0,
            ow = sz + 4.0,
            oh = sz + 4.0,
            inner = strip_outer_svg(&inner_svg),
        ));

        // Hanging wooden sign below block
        let sw = (pn.node.label.len() as f32 * 6.8 + 18.0).clamp(64.0, 148.0);
        let sx = pn.x - sw * 0.5;
        let sy = by + sz + 4.0;
        out.push_str(&format!(
            r##"<rect x="{sx:.1}" y="{sy:.1}" width="{sw:.1}" height="20" fill="#96683A" stroke="#000000" stroke-width="2"/>
                <rect x="{ix:.1}" y="{iy:.1}" width="{iw:.1}" height="2" fill="#D8AC71"/>
                <text x="{tx:.1}" y="{ty:.1}" text-anchor="middle" font-family="Atkinson Hyperlegible, sans-serif" font-size="11" font-weight="700" fill="#FFF6E4">{lbl}</text>
            </g>"##,
            ix = sx + 2.0,
            iy = sy + 2.0,
            iw = sw - 4.0,
            tx = pn.x,
            ty = sy + 14.0,
            lbl = escape_xml(&pn.node.label),
        ));
    }

    if include_disclosure {
        out.push_str(&format!(
            r##"<text x="{cx:.1}" y="{by:.1}" text-anchor="middle" font-family="Atkinson Hyperlegible, sans-serif" font-size="11" fill="#A9A4BC">{disc}</text>"##,
            cx = layout.width * 0.5,
            by = layout.height - 8.0,
            disc = escape_xml(AI_DISCLOSURE_TEXT),
        ));
    }

    out.push_str("</svg>");
    out
}

fn strip_outer_svg(svg: &str) -> &str {
    let start = svg.find('>').map(|i| i + 1).unwrap_or(0);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    if start < end {
        &svg[start..end]
    } else {
        ""
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Interactive Mind Map canvas component with drag-pan, wheel/button zoom (`0.5x–2.0x`),
/// and node click -> `#2D0A63` purple-bordered Mini Card -> `"Open popup"` (`PRD §10.6`).
#[component]
pub fn MindMapView(
    payload: MindMapPayload,
    #[prop(into)] on_open_ku: Callback<String>,
    #[prop(into, optional)] on_open_atlas: Option<Callback<()>>,
) -> impl IntoView {
    let theme_store = use_context::<ThemeStore>();
    let pan_x = RwSignal::new(0.0f32);
    let pan_y = RwSignal::new(0.0f32);
    let zoom = RwSignal::new(1.0f32);
    let dragging = RwSignal::new(Option::<(f32, f32, f32, f32)>::None);
    let selected_node = RwSignal::new(Option::<MindMapNode>::None);

    let (center, nodes, edges) = match payload {
        MindMapPayload::Available {
            center,
            nodes,
            edges,
            ..
        } => (center, nodes, edges),
        MindMapPayload::Skipped { .. } => {
            // FR-602/603: NEVER render an empty or placeholder map!
            return view! { <div style="display:none;" /> }.into_any();
        }
    };

    let layout = compute_radial_layout(&center, &nodes, &edges, 600.0, 320.0);
    let nodes_for_click = layout.nodes.clone();
    let layout_for_svg = layout.clone();

    let svg_markup = Memo::new(move |_| {
        let (theme, cb) = match theme_store {
            Some(ts) => (ts.theme.get(), ts.colorblind_patterns.get()),
            None => (emc_core::WorldTheme::ClassicOverworld, false),
        };
        let atlas = ProceduralAtlas::build(theme, 0x9F27_C0DE);
        build_mindmap_svg(&layout_for_svg, &atlas, cb, false)
    });

    view! {
        <div>
            <div
                class="mc-mindmap-wrap"
                data-testid="mindmap-canvas"
                on:pointerdown=move |ev: web_sys::PointerEvent| {
                    dragging.set(Some((
                        ev.client_x() as f32,
                        ev.client_y() as f32,
                        pan_x.get_untracked(),
                        pan_y.get_untracked(),
                    )));
                }
                on:pointermove=move |ev: web_sys::PointerEvent| {
                    if let Some((sx, sy, ox, oy)) = dragging.get_untracked() {
                        pan_x.set(ox + (ev.client_x() as f32 - sx));
                        pan_y.set(oy + (ev.client_y() as f32 - sy));
                    }
                }
                on:pointerup=move |_| dragging.set(None)
                on:pointerleave=move |_| dragging.set(None)
                on:wheel=move |ev: web_sys::WheelEvent| {
                    ev.prevent_default();
                    let factor = if ev.delta_y() < 0.0 { 1.12 } else { 0.89 };
                    zoom.update(|z| *z = (*z * factor).clamp(0.5, 2.0));
                }
            >
                <div
                    style=move || format!(
                        "width:100%;height:100%;transform:translate({:.1}px,{:.1}px) scale({:.2});transform-origin:center center;",
                        pan_x.get(),
                        pan_y.get(),
                        zoom.get()
                    )
                    inner_html=move || svg_markup.get()
                />

                // Accessible interactive node buttons positioned over the mind map for keyboard & click selection
                <div style="position:absolute;top:8px;right:8px;display:flex;flex-wrap:wrap;gap:4px;max-width:220px;justify-content:flex-end;">
                    {nodes_for_click.into_iter().map(|pn| {
                        let node_clone = pn.node.clone();
                        let label = pn.node.label.clone();
                        view! {
                            <button
                                type="button"
                                class="mc-btn"
                                style="padding:3px 7px;font-size:12px;"
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    let _ = play_global_sound(&SoundCue::UiClick);
                                    selected_node.set(Some(node_clone.clone()));
                                }
                            >
                                {label}
                            </button>
                        }
                    }).collect::<Vec<_>>()}
                </div>

                {move || {
                    selected_node.get().map(|node| {
                        let ku_opt = node.ku_id.clone();
                        let title = node.label.clone();
                        view! {
                            <div class="mc-mindmap-minicard" data-testid="mindmap-minicard">
                                <McTooltip title=title>
                                    <div style="margin-bottom:8px;">
                                        "Connected concept node in your PDF concept graph."
                                    </div>
                                    <div style="display:flex;gap:6px;">
                                        {ku_opt.map(|kid| {
                                            view! {
                                                <McButton
                                                    variant=McButtonVariant::Xp
                                                    on_click=Callback::new(move |_| on_open_ku.run(kid.clone()))
                                                >
                                                    "Open Popup"
                                                </McButton>
                                            }
                                        })}
                                        <McButton on_click=Callback::new(move |_| selected_node.set(None))>
                                            "Dismiss"
                                        </McButton>
                                    </div>
                                </McTooltip>
                            </div>
                        }
                    })
                }}
            </div>

            <div class="mc-mindmap-bar">
                <McButton
                    aria_label="Zoom in mind map"
                    on_click=Callback::new(move |_| zoom.update(|z| *z = (*z * 1.2).clamp(0.5, 2.0)))
                >"+"</McButton>
                <McButton
                    aria_label="Zoom out mind map"
                    on_click=Callback::new(move |_| zoom.update(|z| *z = (*z / 1.2).clamp(0.5, 2.0)))
                >"−"</McButton>
                <McButton
                    on_click=Callback::new(move |_| {
                        pan_x.set(0.0);
                        pan_y.set(0.0);
                        zoom.set(1.0);
                    })
                >"Reset View"</McButton>
                {move || {
                    #[cfg(feature = "p1-atlas")]
                    {
                        on_open_atlas.map(|cb| {
                            view! {
                                <McButton
                                    variant=McButtonVariant::Amethyst
                                    on_click=Callback::new(move |_| cb.run(()))
                                >
                                    "Open in Atlas"
                                </McButton>
                            }
                        })
                    }
                    #[cfg(not(feature = "p1-atlas"))]
                    {
                        let _ = on_open_atlas;
                        Option::<()>::None
                    }
                }}
                <span style="margin-left:auto;font-size:13px;color:var(--text-secondary-on-silver);">
                    {move || format!("Zoom {:.0}% · drag to pan", zoom.get() * 100.0)}
                </span>
            </div>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_radial_layout_is_deterministic_and_places_center_at_origin() {
        let nodes = vec![
            MindMapNode {
                id: "cn_root".into(),
                label: "Photosynthesis".into(),
                style: MindMapNodeStyle::GrassBlock,
                ku_id: Some("ku_1".into()),
            },
            MindMapNode {
                id: "cn_a".into(),
                label: "Light Stage".into(),
                style: MindMapNodeStyle::KnowledgeOre,
                ku_id: Some("ku_2".into()),
            },
            MindMapNode {
                id: "cn_b".into(),
                label: "Calvin Cycle".into(),
                style: MindMapNodeStyle::Crystal,
                ku_id: Some("ku_3".into()),
            },
        ];
        let edges = vec![
            MindMapEdge {
                from: "cn_root".into(),
                to: "cn_a".into(),
                label: "stage 1".into(),
                loops_back: false,
            },
            MindMapEdge {
                from: "cn_root".into(),
                to: "cn_b".into(),
                label: "stage 2".into(),
                loops_back: false,
            },
            MindMapEdge {
                from: "cn_b".into(),
                to: "cn_a".into(),
                label: "recycles".into(),
                loops_back: true,
            },
        ];
        let l1 = compute_radial_layout("cn_root", &nodes, &edges, 600.0, 320.0);
        let l2 = compute_radial_layout("cn_root", &nodes, &edges, 600.0, 320.0);
        assert_eq!(l1, l2);
        assert_eq!(l1.nodes[0].x, 300.0);
        assert_eq!(l1.nodes[0].y, 160.0);

        let atlas = ProceduralAtlas::build(emc_core::WorldTheme::ClassicOverworld, 0x9F27_C0DE);
        let svg = build_mindmap_svg(&l1, &atlas, false, true);
        assert!(svg.contains("Photosynthesis"));
        assert!(svg.contains("loops back"));
        assert!(svg.contains(AI_DISCLOSURE_TEXT));
    }
}
