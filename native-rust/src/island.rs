//! Geometry, animation and hit testing for the top-edge island.
//! RECTs in a Frame are physical pixels relative to the stable popup. Only
//! Layout::host is in virtual-desktop screen coordinates.
use std::cell::RefCell;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget { Camera, Focus, Stopwatch, Note, Clipboard }

impl Widget {
    pub fn height_key(self)->&'static str {match self {
        Self::Camera=>"cameraWidgetHeight",Self::Focus=>"focusWidgetHeight",Self::Stopwatch=>"stopwatchWidgetHeight",
        Self::Note=>"noteWidgetHeight",Self::Clipboard=>"clipboardWidgetHeight",
    }}
    pub fn default_height(self)->i32 {if self==Self::Camera{40}else{400}}
    pub fn min_height(self)->i32 {if self==Self::Camera{40}else{120}}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement { Left, Center, Right }

#[derive(Clone)]
pub struct Frame {
    pub body: RECT,
    pub widgets: Vec<(Widget, RECT)>,
    pub widget_view: RECT,
    pub progress: f32,
    pub body_alpha: f32,
    pub header_progress: f32,
    pub widgets_alpha: u8,
    pub expanded: bool,
    pub animating: bool,
    pub radius: i32,
    pub expanded_body: RECT,
    /// The island grows upward from a taskbar along the bottom edge.
    pub up: bool,
}

impl Frame {
    pub fn visible_workspace(&self,scale:f32)->RECT{
        let pad=(6.0*scale).ceil() as i32;
        RECT{left:self.body.left+pad,right:self.body.right-pad,top:(46.0*scale).round() as i32,
            bottom:self.body.bottom-(10.0*scale).round() as i32}
    }
    /// How far down the window a moving upward island is shown. Its header leads
    /// and its square edge stays on the taskbar. Geometry and drawing keep the
    /// body at the top. The window itself never moves, because Windows can show
    /// a new position and new pixels in different frames.
    pub fn drop(&self)->i32{
        if self.up && self.animating{self.expanded_body.bottom-self.body.bottom}else{0}
    }
    pub fn workspace_offset(&self)->i32{
        (self.body.left+self.body.right-self.expanded_body.left-self.expanded_body.right)/2
    }
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {left:x, top:y, right:x+w, bottom:y+h}
}

fn anchor(total: i32, width: i32, placement: Placement) -> i32 {
    match placement {
        Placement::Left => 0,
        Placement::Center => (total-width)/2,
        Placement::Right => total-width,
    }
}

#[derive(Clone)]
pub struct Layout {
    pub host: RECT,
    pub scale: f32,
    pub limit: i32,
    closed: RECT,
    open: RECT,
    widget_view: RECT,
    widgets: Vec<(Widget,RECT)>,
    closed_radius: i32,
    open_radius: i32,
    up: bool,
}

pub(crate) const WIDTH_RANGE:(i32,i32)=(50,840);
pub(crate) const HEIGHT_RANGE:(i32,i32)=(24,160);

impl Layout {
    pub fn new(work:RECT, dpi:u32, zoom:i32, placement:Placement, height:i32, widgets:&[Widget])->Self {
        Self::sized(work,dpi,zoom,placement,height,widgets,(144,40),Widget::default_height)
    }
    pub fn sized(work:RECT,dpi:u32,zoom:i32,placement:Placement,height:i32,widgets:&[Widget],compact:(i32,i32),card_height:impl Fn(Widget)->i32)->Self {
        let device = dpi.max(48) as f32 / 96.0;
        let scale = device * zoom.clamp(75,175) as f32 / 100.0;
        let px = |dip:i32| ((dip as f32 * scale).round() as i32).max(1);
        let width=(work.right-work.left).max(1);
        let limit=((work.bottom-work.top).max(1)*9/10).max(1);
        let margin=px(12).min(width/20);
        let available=(width-margin*2).max(1);
        let gap=px(8);
        let card_space=if widgets.is_empty(){0}else{(gap+px(90)).min(available/3)};
        let base=px(compact.0.clamp(WIDTH_RANGE.0,WIDTH_RANGE.1)).min(available-card_space);
        let small_height=px(compact.1.clamp(HEIGHT_RANGE.0,HEIGHT_RANGE.1)).min(limit);
        let large_width=px(840).min(available);
        let large_height=px(height.max(300)).min(limit);
        let card_width=|kind:Widget|px(if kind==Widget::Camera{292}else{400});
        let natural_width=widgets.iter().fold(base,|w,&kind|w+gap+card_width(kind));
        let train_width=natural_width.min(available);
        let small_x=anchor(available,train_width,placement);
        let large_x=anchor(available,large_width,placement);
        // Keep the parent fixed across open/close. The separately owned card
        // strip can extend past it without allocating a monitor-sized bitmap.
        let host_left=small_x.min(large_x);
        let host_right=(small_x+base).max(large_x+large_width);
        let host=rect(work.left+margin+host_left,work.top,host_right-host_left,large_height.max(small_height));
        let closed=rect(small_x-host_left,0,base,small_height);
        let open=rect(large_x-host_left,0,large_width,large_height);
        let mut natural_x=closed.right+gap;
        let mut cards=Vec::with_capacity(widgets.len());
        for &kind in widgets {
            let w=card_width(kind);
            let h=px(card_height(kind).clamp(kind.min_height(),4096)).min(limit);
            cards.push((kind,rect(natural_x,0,w,h)));
            natural_x+=w+gap;
        }
        let visible_width=(train_width-base-gap).max(0);
        let card_height=cards.iter().map(|(_,r)|r.bottom).max().unwrap_or(0);
        let widget_view=rect(closed.right+gap,0,visible_width,card_height);
        Self {host,scale,limit,closed,open,widget_view,widgets:cards,
              closed_radius:(20.0*device).round() as i32,open_radius:(26.0*device).round() as i32,up:false}
    }
    /// Hide the compact island, because the taskbar pill takes its place.
    pub fn tucked(mut self)->Self{
        self.closed.bottom=self.closed.top;self
    }
    /// Attach the island to a taskbar edge, growing out of the pill. The side
    /// cards stand on the same edge while the island is closed.
    pub fn from_taskbar(self,work:RECT,pill:RECT,bar:RECT,up:bool)->Self{
        let mut layout=self.tucked();
        let width=layout.open.right-layout.open.left;
        let height=layout.open.bottom;
        let margin=(12.0*layout.scale).round() as i32;
        let least=work.left+margin.min((work.right-work.left-width).max(0)/2);
        let left=((pill.left+pill.right-width)/2).min(work.right-(least-work.left)-width).max(least);
        let host_left=left.min(pill.left);
        layout.host=rect(host_left,if up{bar.top-height}else{bar.bottom},(left+width).max(pill.right)-host_left,height);
        layout.open=rect(left-host_left,0,width,height);
        layout.closed=rect(pill.left-host_left,0,pill.right-pill.left,0);
        layout.up=up;
        if let (Some(first),Some(last))=(layout.widgets.first(),layout.widgets.last()){
            let (start,tallest)=(first.1.left,layout.widget_view.bottom);
            let view=(last.1.right-start).min((work.right-work.left-2*margin).max(1));
            // Do not follow the pill. A running timer resizes it every second and
            // can send it to the other side while one of the cards is in use.
            let x=work.right-margin-view-host_left;
            // The host is as tall as the open island. Its lower edge is the taskbar.
            let top=if up{height-tallest}else{0};
            layout.widget_view=rect(x,top,view,tallest);
            for (_,card) in &mut layout.widgets{
                let (w,h)=(card.right-card.left,card.bottom-card.top);
                *card=rect(card.left-start+x,if up{height-h}else{0},w,h);
            }
        }
        layout
    }

    fn sample(&self,p:f32,alpha:f32,expanded:bool,animating:bool)->Frame {
        let interp=|a:i32,b:i32|(a as f32+(b-a) as f32*p).round() as i32;
        let body=RECT {left:interp(self.closed.left,self.open.left),top:0,
                       right:interp(self.closed.right,self.open.right),bottom:interp(self.closed.bottom,self.open.bottom)};
        Frame {body,expanded_body:self.open,progress:p,body_alpha:alpha,header_progress:p,widgets_alpha:255,expanded,animating,
               radius:interp(self.closed_radius,self.open_radius),
               widgets:if !expanded && !animating{self.widgets.clone()}else{vec![]},widget_view:self.widget_view,up:self.up}
    }
}

fn bezier(t:f32, x1:f32,y1:f32,x2:f32,y2:f32)->f32 {
    if t<=0.0{return 0.0}
    if t>=1.0{return 1.0}
    let sample=|k:f32,a:f32,b:f32| {
        let inv=1.0-k;
        3.0*inv*inv*k*a+3.0*inv*k*k*b+k*k*k
    };
    let (mut low,mut high)=(0.0,1.0);
    for _ in 0..18 {
        let mid=(low+high)*0.5;
        if sample(mid,x1,x2)<t{low=mid}else{high=mid}
    }
    sample((low+high)*0.5,y1,y2)
}

#[derive(Clone,Copy)]
struct Motion {
    from:f32,
    alpha_from:f32,
    header_from:f32,
    target:f32,
    duration:f32,
    since:Option<Instant>,
}

struct Model {
    layout:Layout,
    p:f32,
    alpha:f32,
    header:f32,
    reveal_since:Option<Instant>,
    widgets_alpha:u8,
    expanded:bool,
    motion:Option<Motion>,
}

impl Model {
    fn new(layout:Layout, expanded:bool)->Self {
        let endpoint=if expanded{1.0}else{0.0};
        Self{layout,p:endpoint,alpha:endpoint,header:endpoint,reveal_since:None,widgets_alpha:255,expanded,motion:None}
    }
    fn sample(&mut self, now:Instant) {
        if let Some(m)=self.motion {
            let Some(since)=m.since else{return};
            let ms=now.saturating_duration_since(since).as_secs_f32()*1000.0;
            let shape=bezier(ms/m.duration,0.2,0.7,0.2,1.0);
            self.p=m.from+(m.target-m.from)*shape;
            // CSS transitions shorten reversals from the current displayed value.
            // The header has its own easing clock.
            let css=|from:f32,duration:f32,delay:f32|{
                let distance=(m.target-from).abs();
                if distance==0.0 || ms-delay>=duration*distance{return m.target}
                from+(m.target-from)*bezier((ms-delay)/(duration*distance),0.25,0.1,0.25,1.0)
            };
            self.header=css(m.header_from,180.0,0.0);
            // Reveal the workspace with the displayed outline, including on a
            // delayed tick or reversal. A separate opening delay left the
            // first several expanded frames empty on slower desktops.
            self.alpha=if self.expanded {
                m.alpha_from+(1.0-m.alpha_from)*shape
            }else{css(m.alpha_from,100.0,0.0)};
            if ms>=m.duration && self.header==m.target && self.alpha==m.target {
                self.p=m.target;
                self.motion=None;
                if !self.expanded && !self.layout.widgets.is_empty(){
                    self.reveal_since=Some(now);
                }else{self.widgets_alpha=255;}
            }
        }
        if let Some(since)=self.reveal_since {
            let t=now.saturating_duration_since(since).as_secs_f32()/0.100;
            self.widgets_alpha=(255.0*bezier(t,0.25,0.1,0.25,1.0)).round() as u8;
            if t>=1.0{self.reveal_since=None;}
        }
    }
    fn sample_display_frame(&mut self,now:Instant){
        if let Some(m)=self.motion.as_mut(){
            if let Some(since)=m.since{
                let ms=now.saturating_duration_since(since).as_secs_f32()*1000.0;
                let distance=m.target-m.from;
                let next=bezier(ms/m.duration,0.2,0.7,0.2,1.0);
                // Win32 timers can be delayed by live controls or the compositor.
                // Preserve the easing curve without skipping most of a transition.
                if distance.abs()>0.01{
                    let previous=(self.p-m.from)/distance;
                    if next>previous+0.18{
                        let max_time=bezier(previous+0.18,0.7,0.2,1.0,0.2)*m.duration;
                        m.since=Some(now-std::time::Duration::from_secs_f32(max_time/1000.0));
                    }
                }
            }
        }
        self.sample(now);
    }

    fn first_frame_presented(&mut self,now:Instant){
        if let Some(motion)=self.motion.as_mut(){motion.since.get_or_insert(now);}
    }
    fn request(&mut self,open:bool,immediate:bool) {
        // Reverse from the last presented frame. No screen update occurs
        // between the previous timer tick and this input event.
        let target=if open{1.0}else{0.0};
        if immediate {
            self.motion=None;self.p=target;self.alpha=target;self.header=target;self.expanded=open;
            self.reveal_since=None;self.widgets_alpha=255;return
        }
        if self.expanded==open{return}
        let duration=((if open{220.0}else{180.0})*f32::abs(target-self.p)).max(60.0);
        self.motion=Some(Motion{from:self.p,alpha_from:self.alpha,header_from:self.header,target,duration,since:None});
        self.reveal_since=None;self.widgets_alpha=0;
        self.expanded=open;
    }
    fn frame(&self)->Frame{
        let mut frame=self.layout.sample(self.p,self.alpha,self.expanded,self.motion.is_some());
        frame.header_progress=self.header;
        frame.widgets_alpha=self.widgets_alpha;
        frame
    }
    fn needs_tick(&self)->bool{self.motion.is_some() || self.reveal_since.is_some()}
}

thread_local! {
    static MODEL:RefCell<Option<Model>>=const{RefCell::new(None)};
}

pub fn configure(layout:Layout,expanded:bool){
    MODEL.with(|s|match &mut *s.borrow_mut(){
        Some(m)=>m.layout=layout,
        slot@None=>*slot=Some(Model::new(layout,expanded))
    });
}
pub(crate) fn current_layout()->Option<Layout>{MODEL.with(|s|s.borrow().as_ref().map(|m|m.layout.clone()))}
pub fn request(open:bool,immediate:bool){
    MODEL.with(|s|if let Some(m)=s.borrow_mut().as_mut(){m.request(open,immediate);});
}
pub fn first_frame_presented(){
    MODEL.with(|s|if let Some(model)=s.borrow_mut().as_mut(){model.first_frame_presented(Instant::now());});
}
pub fn cards_presented(){
    MODEL.with(|s|if let Some(m)=s.borrow_mut().as_mut(){
        if m.reveal_since.is_some() && m.widgets_alpha==0{m.reveal_since=Some(Instant::now());}
    });
}
pub fn sample(){
    MODEL.with(|s|if let Some(m)=s.borrow_mut().as_mut(){m.sample_display_frame(Instant::now());});
}
#[cfg(test)]
pub fn sample_after(elapsed:std::time::Duration){
    MODEL.with(|s|if let Some(model)=s.borrow_mut().as_mut(){
        model.first_frame_presented(Instant::now());
        let since=model.motion.and_then(|motion|motion.since).expect("motion capture needs an active transition");
        model.sample(since+elapsed);
    });
}
pub fn needs_tick()->bool{
    MODEL.with(|s|s.borrow().as_ref().is_some_and(Model::needs_tick))
}
pub fn frame()->Frame{
    MODEL.with(|s|s.borrow().as_ref().map(Model::frame).unwrap_or_else(||{
        Layout::new(rect(0,0,1024,768),96,100,Placement::Center,300,&[]).sample(0.0,0.0,false,false)
    }))
}
pub fn scale_and_limit()->(f32,i32){
    MODEL.with(|s|s.borrow().as_ref().map(|m|(m.layout.scale,m.layout.limit)).unwrap_or((1.0,720)))
}
pub fn same_rect(a:RECT,b:RECT)->bool{
    a.left==b.left && a.top==b.top && a.right==b.right && a.bottom==b.bottom
}

fn region(frame:&Frame)->HRGN {
    let r=frame.body;
    let rad=frame.radius.min((r.right-r.left)/2).min(r.bottom-r.top).max(0);
    unsafe {
        // Extending the round rectangle past the surface before clipping puts
        // the square edge directly against the display edge or the taskbar.
        let mask=CreateRectRgn(r.left,r.top,r.right,r.bottom);
        if mask.is_null() || rad==0{return mask}
        let rounded=if frame.up{CreateRoundRectRgn(r.left,r.top,r.right+1,r.bottom+rad+1,rad*2,rad*2)}
            else{CreateRoundRectRgn(r.left,r.top-rad,r.right+1,r.bottom+1,rad*2,rad*2)};
        if rounded.is_null(){return mask}
        CombineRgn(mask,mask,rounded,windows_sys::Win32::Graphics::Gdi::RGN_AND);
        DeleteObject(rounded);
        mask
    }
}

pub fn apply_region(hwnd:HWND,frame:&Frame){
    unsafe {
        let mask=region(frame);
        // A visible window needs its new margins repainted even where no
        // child HWND extends past the previous region (e.g. Week to Year).
        let redraw=windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd);
        if !mask.is_null() && SetWindowRgn(hwnd,mask,redraw)==0{DeleteObject(mask);}
    }
}
pub fn contains(frame:&Frame,x:i32,y:i32)->bool{
    let r=frame.body;
    if x<r.left || x>=r.right || y<r.top || y>=r.bottom{return false}
    // Mirror an upward island, whose rounded corners are at the top.
    let y=if frame.up{r.top+r.bottom-1-y}else{y};
    let rad=frame.radius.min((r.right-r.left)/2).min(r.bottom-r.top).max(0);
    if y<r.bottom-rad || (x>=r.left+rad && x<r.right-rad){return true}
    let cx=if x<r.left+rad{r.left+rad}else{r.right-rad};
    let cy=r.bottom-rad;
    let dx=x as f32+0.5-cx as f32;
    let dy=y as f32+0.5-cy as f32;
    dx*dx+dy*dy<=(rad*rad) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null,null_mut};
    use std::time::Duration;
    use windows_sys::Win32::Graphics::Gdi::{GetWindowRgn,PtInRegion};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW,DestroyWindow,WS_POPUP};

    #[test]
    fn shared_host_preserves_all_three_original_anchors_and_pixel_sizes() {
        let work=rect(-1920,48,1920,1032);
        for (placement,small,large) in [(Placement::Left,-1908,-1908),(Placement::Center,-1032,-1380),(Placement::Right,-156,-852)] {
            let layout=Layout::new(work,96,100,placement,300,&[]);
            let closed=layout.sample(0.,0.,false,false);
            let open=layout.sample(1.,1.,true,false);
            assert_eq!(layout.host.left+closed.body.left,small);
            assert_eq!(layout.host.left+open.body.left,large);
            assert_eq!(layout.host.top,48);
            assert_eq!((closed.body.right-closed.body.left,closed.body.bottom),(144,40));
            assert_eq!((open.body.right-open.body.left,open.body.bottom),(840,300));
            assert_eq!((closed.radius,open.radius),(20,26));
        }
        let high=Layout::new(rect(2200,12,1800,1200),144,125,Placement::Right,420,&[]);
        assert_eq!(high.open.right-high.open.left,1575);
        assert_eq!(high.open.bottom,788);
        assert_eq!(high.host.right,4000-23);
        let tiny=Layout::new(rect(0,0,500,300),192,175,Placement::Center,2000,&[]);
        assert!(tiny.open.right-tiny.open.left<=500);
        assert_eq!(tiny.open.bottom,270);
    }

    #[test]
    fn taskbar_island_grows_from_the_pill_and_stays_attached_and_on_screen(){
        let work=rect(0,0,1280,752);
        let bar=rect(0,752,1280,48);
        let layout=|pill:RECT,bar:RECT,work:RECT,up|Layout::sized(work,96,100,Placement::Center,300,&[],(180,40),Widget::default_height).from_taskbar(work,pill,bar,up);
        let pill=rect(912,756,180,40);
        let up=layout(pill,bar,work,true);
        assert_eq!((up.host.left,up.host.top,up.host.right,up.host.bottom),(428,452,1268,752),"clamped to the right margin");
        for step in 0..=10{
            let f=up.sample(step as f32/10.,1.,true,step<10);
            assert_eq!(up.host.top+f.drop()+f.body.bottom,752,"the square edge never leaves the taskbar");
            assert!(up.host.left+f.body.left>=0 && up.host.left+f.body.right<=1268);
        }
        let closed=up.sample(0.,0.,false,false);
        assert_eq!((up.host.left+closed.body.left,closed.body.right-closed.body.left,closed.body.bottom),(912,180,0));
        assert!(!contains(&closed,closed.body.left+20,0),"the closed island takes no input");
        let open=up.sample(1.,1.,true,false);
        assert!(!contains(&open,open.body.left,0) && contains(&open,open.body.left,299));
        // A pill on the far left, and a taskbar along the top edge.
        let left=layout(rect(6,756,180,40),bar,work,true);
        assert_eq!((left.host.left,left.open.left,left.closed.left),(6,6,0));
        let down=layout(rect(912,4,180,40),rect(0,0,1280,48),rect(0,48,1280,752),false);
        assert_eq!(down.sample(0.5,1.,true,true).drop(),0);
        let f=down.sample(1.,1.,true,false);
        assert_eq!((down.host.top,down.host.bottom),(48,348));
        assert!(contains(&f,f.body.left,0) && !contains(&f,f.body.left,299));
        // Opening is centered on the pill when there is room on both sides.
        let wide=layout(rect(1700,1396,200,40),rect(0,1392,2560,48),rect(0,0,2560,1392),true);
        assert_eq!(wide.host.left+wide.open.left,1380);
    }

    #[test]
    fn side_cards_stand_on_the_taskbar_and_stay_on_screen(){
        let kinds=[Widget::Camera,Widget::Focus,Widget::Note];
        let heights=|w:Widget|match w{Widget::Focus=>200,w=>w.default_height()};
        let layout=|kinds:&[Widget],pill:RECT,bar:RECT,work:RECT,up|
            Layout::sized(work,96,100,Placement::Center,300,kinds,(180,40),heights).from_taskbar(work,pill,bar,up);
        let screen=|l:&Layout,r:RECT|(r.left+l.host.left,r.top+l.host.top,r.right+l.host.left,r.bottom+l.host.top);
        let (bar,work)=(rect(0,1392,2560,48),rect(0,0,2560,1392));
        let l=layout(&kinds,rect(1700,1396,200,40),bar,work,true);
        let f=l.sample(0.,0.,false,false);
        // Cards keep their sizes and spacing, and all rest on the taskbar.
        assert_eq!(screen(&l,f.widgets[0].1),(1440,1352,1732,1392));
        assert_eq!(screen(&l,f.widgets[1].1),(1740,1192,2140,1392));
        assert_eq!(screen(&l,f.widgets[2].1),(2148,992,2548,1392));
        assert_eq!(screen(&l,f.widget_view),(1440,992,2548,1392));
        assert!(l.sample(1.,1.,true,false).widgets.is_empty());
        // They stay there when the pill grows or moves to the left side.
        for pill in [rect(912,756,180,40),rect(880,756,212,40),rect(6,756,300,40)]{
            let l=layout(&kinds[2..],pill,rect(0,752,1280,48),rect(0,0,1280,752),true);
            assert_eq!(screen(&l,l.widget_view),(868,352,1268,752));
        }
        // A strip wider than the screen scrolls instead of leaving it.
        let l=layout(&kinds,rect(700,756,180,40),rect(0,752,900,48),rect(0,0,900,752),true);
        assert_eq!(screen(&l,l.widget_view),(12,352,888,752));
        // Below a taskbar along the top edge they hang as before.
        let l=layout(&kinds,rect(912,4,180,40),rect(0,0,1280,48),rect(0,48,1280,800),false);
        let f=l.sample(0.,0.,false,false);
        assert!(f.widgets.iter().all(|w|w.1.top+l.host.top==48));
    }

    #[test]
    fn custom_compact_size_preserves_expanded_bounds_and_widget_spacing(){
        for placement in [Placement::Left,Placement::Center,Placement::Right]{
            let layout=|size| Layout::sized(rect(20,48,1920,1080),144,100,placement,340,
                &[Widget::Camera],size,Widget::default_height);
            let original=layout((144,40));
            let custom=layout((300,62));
            assert_eq!((custom.closed.right-custom.closed.left,custom.closed.bottom),(450,93));
            assert_eq!(custom.widgets[0].1.left-custom.closed.right,12);
            assert_eq!(custom.widgets[0].1.bottom,60);
            assert_eq!(custom.host.left+custom.open.left,original.host.left+original.open.left);
            assert_eq!((custom.open.right-custom.open.left,custom.open.bottom),(1260,510));
            let f=custom.sample(0.,0.,false,false);
            assert!(contains(&f,f.body.left+225,92));
            assert!(!contains(&f,f.body.left+225,93));
        }
    }

    #[test]
    fn side_card_viewport_clips_the_train_without_shrinking_the_individual_cards() {
        let kinds=[Widget::Camera,Widget::Focus,Widget::Stopwatch,Widget::Note,Widget::Clipboard];
        let layout=Layout::new(rect(0,0,1024,768),96,100,Placement::Center,300,&kinds);
        let f=layout.sample(0.,0.,false,false);
        assert_eq!(f.widgets.len(),5);
        assert_eq!(f.widgets[0].1.left-f.body.right,8);
        assert_eq!((f.widgets[0].1.right-f.widgets[0].1.left,f.widgets[0].1.bottom),(292,40));
        assert_eq!(f.widgets[1].1.left-f.widgets[0].1.right,8);
        assert_eq!((f.widgets[1].1.right-f.widgets[1].1.left,f.widgets[1].1.bottom),(400,400));
        assert_eq!(layout.host.left+f.widget_view.right,1012);
        assert!(f.widgets.last().unwrap().1.right>f.widget_view.right);
        assert!(layout.sample(0.5,0.2,true,true).widgets.is_empty());
        assert!(layout.sample(1.,1.,true,false).widgets.is_empty());
    }

    #[test]
    fn cold_destination_setup_does_not_spend_the_opening_transition(){
        let start=Instant::now();
        let layout=Layout::new(rect(0,0,1920,1080),96,100,Placement::Center,300,&[]);
        let mut model=Model::new(layout,false);
        model.request(true,false);
        let ready=start+Duration::from_millis(750);
        model.sample(ready);
        assert_eq!(model.p,0.0);
        model.first_frame_presented(ready);
        model.sample(ready+Duration::from_millis(35));
        assert!(model.p>0.2 && model.p<0.7);
        model.first_frame_presented(ready+Duration::from_millis(185));
        model.sample(ready+Duration::from_millis(220));
        assert_eq!(model.p,1.0);
        assert!(!model.needs_tick());
    }

    #[test]
    fn delayed_display_ticks_preserve_intermediate_widths_before_and_after_a_reversal(){
        let start=Instant::now();
        let layout=Layout::new(rect(0,0,1920,1080),96,100,Placement::Center,300,&[]);
        let mut model=Model::new(layout,true);
        model.request(false,false);model.first_frame_presented(start);
        let mut now=start;
        for _ in 0..3{
            now+=Duration::from_millis(150);
            let previous=model.p;model.sample_display_frame(now);
            assert!(model.p<previous && previous-model.p<0.181);
        }
        let reversed_at=model.p;
        model.request(true,false);model.first_frame_presented(now);
        for _ in 0..8{
            now+=Duration::from_millis(150);
            let previous=model.p;model.sample_display_frame(now);
            assert!(model.p>=previous && model.p-previous<(1.0-reversed_at)*0.181);
        }
        assert_eq!(model.p,1.0);assert!(!model.needs_tick());
    }

    #[test]
    fn geometry_and_content_fade_reverse_from_the_displayed_frame() {
        let start=Instant::now();
        let layout=Layout::new(rect(0,0,1920,1080),96,100,Placement::Center,300,&[]);
        let mut model=Model::new(layout,false);
        model.request(true,false);
        model.first_frame_presented(start);
        model.sample(start+Duration::from_millis(30));
        assert!(model.p>0.20 && model.p<0.6);
        assert_eq!(model.alpha,model.p);
        model.sample(start+Duration::from_millis(80));
        let p=model.p;
        let alpha=model.alpha;
        let before=model.frame().body;
        model.request(false,false);
        model.first_frame_presented(start+Duration::from_millis(80));
        assert!(same_rect(before,model.frame().body));
        assert_eq!(model.alpha,alpha);
        assert!((model.motion.unwrap().duration-(180.0*p).max(60.)).abs()<0.05);
        model.sample(start+Duration::from_millis(115));
        assert!(model.p<p && model.alpha<alpha);
        model.request(true,false);
        model.first_frame_presented(start+Duration::from_millis(115));
        model.sample(start+Duration::from_millis(400));
        assert_eq!((model.p,model.alpha,model.motion.is_none()),(1.0,1.0,true));
        model.request(false,true);
        assert_eq!((model.p,model.alpha,model.motion.is_none()),(0.0,0.0,true));
    }

    #[test]
    fn header_and_cards_have_independent_clocks_and_reduced_motion_settles_them() {
        let start=Instant::now();
        let at=|ms|start+Duration::from_millis(ms);
        let layout=Layout::new(rect(0,0,1920,1080),96,100,Placement::Center,300,&[Widget::Note]);
        let mut model=Model::new(layout,false);
        model.request(true,false);
        model.first_frame_presented(start);
        model.sample(at(35));
        assert!(model.header>0.0 && model.header<model.p && model.alpha==model.p);
        model.sample(at(220));
        model.request(false,false);
        model.first_frame_presented(at(220));
        model.sample(at(399));
        assert!(model.frame().widgets.is_empty());
        model.sample(at(400));
        assert_eq!((model.frame().widgets.len(),model.frame().widgets_alpha),(1,0));
        model.sample(at(450));
        assert!((202..=207).contains(&model.frame().widgets_alpha));
        model.request(true,false);
        model.first_frame_presented(at(450));
        assert!(model.frame().widgets.is_empty());
        model.request(false,true);
        assert_eq!((model.frame().widgets.len(),model.frame().widgets_alpha),(1,255));
        assert!(!model.needs_tick());
    }

    #[test]
    fn native_region_leaves_desktop_and_rounded_corners_outside_the_hwnd() {
        let layout=Layout::new(rect(0,0,1920,1080),96,100,Placement::Center,300,&[]);
        let f=layout.sample(0.,0.,false,false);
        unsafe{
            let class:Vec<u16>="STATIC\0".encode_utf16().collect();
            let window=CreateWindowExW(0,class.as_ptr(),null(),WS_POPUP,0,0,840,300,null_mut(),null_mut(),null_mut(),null());
            assert!(!window.is_null());
            apply_region(window,&f);
            let mask=CreateRectRgn(0,0,0,0);
            assert!(GetWindowRgn(window,mask)>0);
            for (x,y,want) in [
                (f.body.left,0,true),(f.body.right-1,0,true),(f.body.left-1,20,false),
                (f.body.left,39,false),(f.body.left+25,39,true),(f.body.right-1,39,false),
                ((f.body.left+f.body.right)/2,100,false),
            ]{
                assert_eq!(PtInRegion(mask,x,y)!=0,want,"real region at {x},{y}");
                assert_eq!(contains(&f,x,y),want,"hover hit at {x},{y}");
            }
            DeleteObject(mask);DestroyWindow(window);
        }
    }
}
