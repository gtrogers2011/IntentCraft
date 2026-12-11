#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke as EStroke, Vec2};
use intent_core::{EntityRecord, SemanticKind, World};
use intent_graph::{bind_entity, EdgeKind, NodeId, NodeKind, SemanticGraph};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

const PROJECT_FILE: &str = "intentcraft-project.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Tool { #[default] Select, Light, Paint, Wind, Reshape }

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PaintStroke { points: Vec<[f32; 2]>, wind: bool }

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Project {
    light: [f32; 2],
    light_intensity: f32,
    hero_width: f32,
    strokes: Vec<PaintStroke>,
}
impl Default for Project {
    fn default() -> Self { Self { light: [0.24, 0.22], light_intensity: 1.0, hero_width: 1.0, strokes: Vec::new() } }
}

#[derive(Clone, Copy)]
struct GraphSources { light: NodeId, hero: NodeId, wind: NodeId }

struct IntentCraftApp {
    project: Project,
    _world: World,
    graph: SemanticGraph,
    sources: GraphSources,
    graph_revision: u64,
    tool: Tool,
    status: String,
    active_stroke: Option<usize>,
    canvas_rect: Option<Rect>,
    undo_stack: Vec<Project>,
}
impl Default for IntentCraftApp {
    fn default() -> Self {
        let mut world = World::default();
        let light_entity = world.spawn(EntityRecord::new("Key Light", SemanticKind::LightSource));
        let hero_entity = world.spawn(EntityRecord::new("Hero", SemanticKind::CharacterRig));
        let wind_entity = world.spawn(EntityRecord::new("Wind Field", SemanticKind::WindSource));
        let mut graph = SemanticGraph::default();
        let light = bind_entity(&mut graph, light_entity);
        let hero = bind_entity(&mut graph, hero_entity);
        let wind = bind_entity(&mut graph, wind_entity);
        let light_field = graph.add_node(NodeKind::LightField);
        let shadow_field = graph.add_node(NodeKind::ShadowField);
        let collision = graph.add_node(NodeKind::CollisionField);
        let cloth = graph.add_node(NodeKind::ClothField);
        let wind_field = graph.add_node(NodeKind::WindField);
        let composite = graph.add_node(NodeKind::PaintComposite);
        graph.add_edge(light, light_field, EdgeKind::Illuminates).expect("valid demo graph");
        graph.add_edge(light_field, shadow_field, EdgeKind::Illuminates).expect("valid demo graph");
        graph.add_edge(shadow_field, composite, EdgeKind::Occludes).expect("valid demo graph");
        graph.add_edge(hero, collision, EdgeKind::CollidesWith).expect("valid demo graph");
        graph.add_edge(hero, cloth, EdgeKind::Deforms).expect("valid demo graph");
        graph.add_edge(cloth, composite, EdgeKind::Deforms).expect("valid demo graph");
        graph.add_edge(wind, wind_field, EdgeKind::AdvectedBy).expect("valid demo graph");
        graph.add_edge(wind_field, cloth, EdgeKind::AdvectedBy).expect("valid demo graph");
        graph.add_edge(wind_field, composite, EdgeKind::AdvectedBy).expect("valid demo graph");
        Self { project: Project::default(), _world: world, graph, sources: GraphSources { light, hero, wind }, graph_revision: 0, tool: Tool::Select, status: "Ready · semantic graph initialized".into(), active_stroke: None, canvas_rect: None, undo_stack: Vec::new() }
    }
}

impl IntentCraftApp {
    fn normalized(&self, pos: Pos2) -> [f32; 2] {
        let r = self.canvas_rect.unwrap_or(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)));
        [((pos.x-r.left())/r.width()).clamp(0.0,1.0), ((pos.y-r.top())/r.height()).clamp(0.0,1.0)]
    }
    fn checkpoint(&mut self) { self.undo_stack.push(self.project.clone()); }
    fn invalidate_graph(&mut self, source: NodeId, label: &str) {
        self.graph_revision += 1;
        let result = self.graph.invalidate(source, self.graph_revision, []).and_then(|_| self.graph.evaluate_dirty());
        self.status = match result { Ok(nodes) => format!("{label} · {} dependent graph nodes evaluated", nodes.len()), Err(err) => format!("Graph evaluation error: {err}") };
    }
    fn undo(&mut self) {
        if let Some(previous) = self.undo_stack.pop() { self.project = previous; self.status = "Undid last canvas edit".into(); }
    }
    fn export_svg(&mut self) {
        let svg = scene_svg(&self.project);
        match fs::write("intentcraft-export.svg", svg) {
            Ok(()) => self.status = "Exported intentcraft-export.svg".into(),
            Err(err) => self.status = format!("SVG export failed: {err}"),
        }
    }
    fn save(&mut self) {
        match serde_json::to_string_pretty(&self.project).and_then(|text| {
            fs::write(PROJECT_FILE, text).map_err(serde_json::Error::io)
        }) {
            Ok(()) => self.status = format!("Saved to {}", PathBuf::from(PROJECT_FILE).display()),
            Err(err) => self.status = format!("Save failed: {err}"),
        }
    }
    fn load(&mut self) {
        match fs::read_to_string(PROJECT_FILE).map_err(|e| e.to_string()).and_then(|text| serde_json::from_str::<Project>(&text).map_err(|e| e.to_string())) {
            Ok(project) => { self.project = project; self.status = format!("Loaded {}", PROJECT_FILE); }
            Err(err) => self.status = format!("Could not load {PROJECT_FILE}: {err}"),
        }
    }
    fn reset(&mut self) { self.checkpoint(); self.project = Project::default(); self.status = "New scene".into(); }

    fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size().max(Vec2::new(320.0, 240.0));
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        self.canvas_rect = Some(rect);
        let p = ui.painter_at(rect);
        draw_scene(&p, rect, &self.project, self.tool);

        if response.drag_started() {
            if self.tool != Tool::Select { self.checkpoint(); }
            if let Some(pos) = response.interact_pointer_pos() {
                let n = self.normalized(pos);
                match self.tool {
                    Tool::Paint | Tool::Wind => {
                        self.project.strokes.push(PaintStroke { points: vec![n], wind: self.tool == Tool::Wind });
                        self.active_stroke = Some(self.project.strokes.len()-1);
                    }
                    Tool::Light => {
                        self.project.light = n;
                        self.invalidate_graph(self.sources.light, "Light → shadow → composite");
                    }
                    Tool::Reshape => {
                        self.project.hero_width = (0.55 + (n[0]-0.5)*1.3).clamp(0.55,1.3);
                        self.invalidate_graph(self.sources.hero, "Silhouette → collision / cloth");
                    }
                    Tool::Select => {}
                }
            }
        }
        if response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let n = self.normalized(pos);
                match self.tool {
                    Tool::Light => { self.project.light = n; self.invalidate_graph(self.sources.light, "Light → shadow → composite"); }
                    Tool::Reshape => { self.project.hero_width = (0.55 + (n[0]-0.5)*1.3).clamp(0.55,1.3); self.invalidate_graph(self.sources.hero, "Silhouette → collision / cloth"); }
                    Tool::Paint | Tool::Wind => {
                        if let Some(i) = self.active_stroke {
                            if let Some(stroke) = self.project.strokes.get_mut(i) { stroke.points.push(n); }
                            if self.tool == Tool::Wind { self.invalidate_graph(self.sources.wind, "Wind → cloth / composite"); }
                            else { self.status = "Paint stroke added".into(); }
                        }
                    }
                    Tool::Select => {}
                }
            }
        }
        if response.drag_stopped() { self.active_stroke = None; }
        if response.clicked() && self.tool == Tool::Light {
            if let Some(pos) = response.interact_pointer_pos() { self.project.light = self.normalized(pos); }
        }
    }
}

impl eframe::App for IntentCraftApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) { self.undo(); }
        ctx.set_visuals(egui::Visuals::dark());
        egui::TopBottomPanel::top("toolbar").exact_height(52.0).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.heading("✳ IntentCraft");
                ui.separator();
                for (tool, label) in [(Tool::Select,"Select"),(Tool::Light,"Move light"),(Tool::Paint,"Paint"),(Tool::Wind,"Wind"),(Tool::Reshape,"Reshape")]{
                    if ui.selectable_label(self.tool==tool,label).clicked(){self.tool=tool;}
                }
                ui.separator();
                if ui.button("Undo").clicked(){self.undo();}
                if ui.button("New").clicked(){self.reset();}
                if ui.button("Save").clicked(){self.save();}
                if ui.button("Load").clicked(){self.load();}
                if ui.button("Export SVG").clicked(){self.export_svg();}
            });
        });
        egui::TopBottomPanel::bottom("status").exact_height(28.0).show(ctx, |ui| {
            ui.horizontal(|ui| { ui.label("● Live semantic scene"); ui.separator(); ui.label(&self.status); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(format!("{} paint strokes", self.project.strokes.len())); }); });
        });
        egui::SidePanel::left("entities").default_width(190.0).resizable(false).show(ctx, |ui| {
            ui.heading("Entities"); ui.add_space(10.0);
            ui.label("☼  Key Light"); ui.label("♙  Hero · shadow caster"); ui.label("〰  Wind field"); ui.separator();
            ui.heading("How to use");
            ui.label("Move light: drag anywhere on canvas."); ui.add_space(5.0);
            ui.label("Paint: draw directly on the canvas."); ui.add_space(5.0);
            ui.label("Wind: paint a wind stroke."); ui.add_space(5.0);
            ui.label("Reshape: drag across the canvas to change the silhouette width.");
            ui.add_space(12.0); ui.separator(); ui.heading("Project");
            ui.label(format!("File: {PROJECT_FILE}"));
            ui.label("Save and Load use this file beside the executable's working folder.");
        });
        egui::SidePanel::right("properties").default_width(210.0).resizable(false).show(ctx, |ui| {
            ui.heading("Properties"); ui.add_space(8.0);
            ui.label("Selected: Key Light");
            ui.add(egui::Slider::new(&mut self.project.light_intensity,0.2..=3.0).text("Intensity"));
            ui.add_space(8.0); ui.label(format!("Light position: {:0.2}, {:0.2}", self.project.light[0],self.project.light[1]));
            ui.separator(); ui.label("Character silhouette");
            ui.add(egui::Slider::new(&mut self.project.hero_width,0.55..=1.30).text("Width"));
            ui.separator();
            ui.label("Semantic links"); ui.label("Light → shadow field"); ui.label("Silhouette → collision"); ui.label("Wind → paint / motion");
            ui.add_space(12.0);
            ui.label("This first native build is an interactive canvas prototype. The graph and visual responses are local; physics and GPU rendering are not connected yet.");
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(12.0)).show(ctx, |ui| {
            ui.label("Scene canvas · drag to edit"); ui.add_space(6.0); self.draw_canvas(ui);
        });
        ctx.request_repaint();
    }
}

fn draw_scene(p: &egui::Painter, rect: Rect, project: &Project, tool: Tool) {
    let w=rect.width(); let h=rect.height();
    p.rect_filled(rect, 4.0, Color32::from_rgb(43,57,72));
    p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(),rect.top()+h*0.48),rect.max),4.0,Color32::from_rgb(59,72,70));
    // distant ridge
    let ridge=[pt(rect,0.0,0.59),pt(rect,0.17,0.48),pt(rect,0.32,0.57),pt(rect,0.5,0.46),pt(rect,0.68,0.57),pt(rect,0.84,0.47),pt(rect,1.,0.55),rect.right_bottom(),rect.left_bottom()];
    p.add(Shape::convex_polygon(ridge.to_vec(),Color32::from_rgb(54,67,77),EStroke::NONE));
    // water plane
    p.add(Shape::convex_polygon(vec![pt(rect,0.64,0.68),pt(rect,0.93,0.68),pt(rect,1.,0.88),pt(rect,0.58,0.88)],Color32::from_rgb(72,111,121),EStroke::NONE));
    for i in 0..6 { let y=0.70+i as f32*0.025; p.line_segment([pt(rect,0.65-i as f32*0.012,y),pt(rect,0.96+i as f32*0.005,y)],EStroke::new(1.0,Color32::from_rgb(147,178,178))); }
    let sun=pt(rect,project.light[0],project.light[1]);
    // shadow derives from light location
    let hero=pt(rect,0.49,0.77); let away=Vec2::new((hero.x-sun.x).signum()*w*0.09, h*0.035);
    let shadow=vec![pt(rect,0.40,0.76),pt(rect,0.57,0.76),pt(rect,0.57,0.79)+away,pt(rect,0.39,0.79)+away];
    p.add(Shape::convex_polygon(shadow,Color32::from_rgba_unmultiplied(20,25,29,160),EStroke::NONE));
    // character silhouette
    let hw=w*0.088*project.hero_width; let cx=hero.x; let head_y=rect.top()+h*0.43; let base=rect.top()+h*0.77;
    let cloak=vec![Pos2::new(cx-hw*0.52,head_y+h*0.055),Pos2::new(cx-hw*0.95,base-h*0.06),Pos2::new(cx-hw*0.8,base),Pos2::new(cx+hw*0.8,base),Pos2::new(cx+hw*0.96,base-h*0.06),Pos2::new(cx+hw*0.52,head_y+h*0.055),Pos2::new(cx,head_y+h*0.02)];
    p.add(Shape::convex_polygon(cloak,Color32::from_rgb(84,68,105),EStroke::new(1.0,Color32::from_rgb(132,113,153))));
    p.circle_filled(Pos2::new(cx,head_y),h*0.043,Color32::from_rgb(211,171,137));
    p.circle_filled(Pos2::new(cx,head_y-h*0.009),h*0.044,Color32::from_rgb(48,42,53));
    p.circle_filled(Pos2::new(cx,head_y+h*0.004),h*0.035,Color32::from_rgb(211,171,137));
    // rim highlight facing light
    let side=if sun.x<cx{1.0}else{-1.0};
    p.line_segment([Pos2::new(cx+side*hw*0.52,head_y+h*0.06),Pos2::new(cx+side*hw*0.88,base-h*0.055)],EStroke::new(3.0,Color32::from_rgb(245,207,151)));
    // light glow and handle
    p.circle_filled(sun,w*project.light_intensity*0.115,Color32::from_rgba_unmultiplied(255,209,132,22));
    p.circle_filled(sun,10.0,Color32::from_rgb(255,221,159)); p.circle_stroke(sun,11.0,EStroke::new(2.0,Color32::WHITE));
    p.text(sun+Vec2::new(14.0,-17.0),Align2::LEFT_CENTER,"KEY LIGHT",FontId::proportional(11.0),Color32::WHITE);
    p.text(pt(rect,0.39,0.82),Align2::LEFT_CENTER,"HERO · SHADOW CASTER",FontId::proportional(10.0),Color32::from_rgb(225,215,242));
    // stored paint and wind strokes
    for stroke in &project.strokes {
        let points:Vec<_>=stroke.points.iter().map(|q|pt(rect,q[0],q[1])).collect();
        if points.len()==1 { p.circle_filled(points[0],3.0,stroke_color(stroke.wind)); }
        else { p.add(Shape::line(points,EStroke::new(if stroke.wind{3.0}else{5.0},stroke_color(stroke.wind)))); }
    }
    let hint=match tool {Tool::Light=>"DRAG TO MOVE LIGHT",Tool::Paint=>"PAINT",Tool::Wind=>"WIND FIELD",Tool::Reshape=>"DRAG TO RESHAPE",Tool::Select=>"SELECT"};
    p.text(rect.left_top()+Vec2::new(12.0,12.0),Align2::LEFT_TOP,hint,FontId::proportional(10.0),Color32::from_rgb(220,230,235));
}
fn stroke_color(wind:bool)->Color32 { if wind {Color32::from_rgb(137,235,205)} else {Color32::from_rgb(245,230,205)} }
fn pt(r:Rect,x:f32,y:f32)->Pos2 { Pos2::new(r.left()+r.width()*x,r.top()+r.height()*y) }

fn scene_svg(project: &Project) -> String {
    let lx = project.light[0] * 1920.0;
    let ly = project.light[1] * 1080.0;
    let cx = 940.0;
    let top = 470.0;
    let half = 169.0 * project.hero_width;
    let dx = if lx < cx { 130.0 } else { -130.0 };
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 0 1920 1080"><defs><linearGradient id="sky" x2="0" y2="1"><stop stop-color="#26364b"/><stop offset=".58" stop-color="#81808a"/><stop offset="1" stop-color="#d09672"/></linearGradient><radialGradient id="glow"><stop stop-color="#ffdc9f" stop-opacity=".55"/><stop offset="1" stop-color="#ffdc9f" stop-opacity="0"/></radialGradient></defs><rect width="1920" height="1080" fill="url(#sky)"/><circle cx="{lx:.1}" cy="{ly:.1}" r="620" fill="url(#glow)"/><path d="M0 620 Q260 470 510 610 Q790 440 1020 610 Q1420 430 1920 600 V1080 H0Z" fill="#36434d"/><rect y="690" width="1920" height="390" fill="#34423f"/><path d="M1080 735 H1770 L1920 950 H1010Z" fill="#486f79"/><path d="M740 838 H1090 L1240 900 H700Z" fill="#14191d" opacity=".6"/><path d="M{left:.1} {shoulder:.1} Q{cx:.1} 430 {right:.1} {shoulder:.1} L{right2:.1} 820 Q940 855 {left2:.1} 820Z" fill="#544469" stroke="#847195" stroke-width="5"/><circle cx="940" cy="465" r="47" fill="#302a35"/><circle cx="940" cy="478" r="38" fill="#d3ab89"/><path d="M{rimx:.1} 530 L{rimx2:.1} 810" stroke="#f5cf97" stroke-width="8" opacity=".9"/><circle cx="{lx:.1}" cy="{ly:.1}" r="19" fill="#ffdd9f" stroke="#fff2d1" stroke-width="5"/>"##,
        lx=lx, ly=ly, cx=cx, left=cx-half*0.55, right=cx+half*0.55, shoulder=top+55.0, right2=cx+half, left2=cx-half, rimx=cx+dx*0.40, rimx2=cx+dx*0.70);
    for stroke in &project.strokes {
        if stroke.points.is_empty() { continue; }
        let mut d = String::new();
        for (i, point) in stroke.points.iter().enumerate() {
            d.push_str(&format!("{} {:.1} {:.1} ", if i == 0 {"M"} else {"L"}, point[0]*1920.0, point[1]*1080.0));
        }
        let (color,width) = if stroke.wind {("#89ebcd",7)} else {("#f5e6cd",11)};
        svg.push_str(&format!("<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"));
    }
    svg.push_str("</svg>");
    svg
}

fn main() -> eframe::Result<()> {
    let options=eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1180.0,760.0]).with_min_inner_size([820.0,560.0]), ..Default::default() };
    eframe::run_native("IntentCraft · Spatial Semantic Canvas",options,Box::new(|_cc|Ok(Box::<IntentCraftApp>::default())))
}
