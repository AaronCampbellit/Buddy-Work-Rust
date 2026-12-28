//! Opt-in visual regression on a private Windows window station. WM_PRINT is
//! dispatched in-process to the normal application window and native children.
use super::*;
use image::{GenericImageView, Rgba, RgbaImage};
use std::{env,fs};

pub(super) unsafe fn render(hwnd:HWND,area:RECT)->RgbaImage {
    render_layers(hwnd,area,true)
}
unsafe fn render_layers(hwnd:HWND,area:RECT,children:bool)->RgbaImage {
    let mut client=RECT::default();assert_ne!(GetClientRect(hwnd,&mut client),0);
    render_in_bounds(hwnd,area,children,client.right,client.bottom)
}
unsafe fn render_in_bounds(hwnd:HWND,area:RECT,children:bool,w:i32,h:i32)->RgbaImage {
    assert!(area.left>=0 && area.top>=0 && area.right<=w && area.bottom<=h);
    let dc=CreateCompatibleDC(null_mut());
    let mut info=BITMAPINFO::default();
    info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>() as _,biWidth:w,biHeight:-h,
        biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()};
    let mut bits=null_mut();
    let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);
    assert!(!dc.is_null() && !bitmap.is_null() && !bits.is_null());
    let original=SelectObject(dc,bitmap);
    // A sentinel supplies transparency outside each HWND's actual shaped hit
    // region. The native surfaces never use this color.
    let bytes=w as usize*h as usize*4;
    for px in std::slice::from_raw_parts_mut(bits.cast::<u8>(),bytes).chunks_exact_mut(4){px.copy_from_slice(&[219,33,233,0]);}
    let flags=PRF_CLIENT|PRF_NONCLIENT|PRF_ERASEBKGND;
    SendMessageW(hwnd,WM_PRINT,dc as _,(if children{flags|PRF_CHILDREN}else{flags}) as _);
    GdiFlush();
    let pixels=std::slice::from_raw_parts(bits.cast::<u8>(),bytes);
    let result=RgbaImage::from_fn((area.right-area.left) as u32,(area.bottom-area.top) as u32,|x,y|{
        let at=((y as usize+area.top as usize)*w as usize+x as usize+area.left as usize)*4;
        let b=pixels[at];let g=pixels[at+1];let r=pixels[at+2];
        if [r,g,b]==[233,33,219]{Rgba([255,255,255,0])}else{Rgba([r,g,b,255])}
    });
    SelectObject(dc,original);DeleteObject(bitmap);DeleteDC(dc);result
}

fn ink(im:&RgbaImage,x:u32,y:u32,w:u32,h:u32)->usize {
    image::imageops::crop_imm(im,x,y,w,h).pixels().filter(|(_,_,p)|p[3]>0 && p[0]<150 && p[1]<150 && p[2]<150).count()
}
fn fixture_pixels(im:&RgbaImage)->usize {
    im.pixels().filter(|p|[[250,103,81],[16,171,168],[239,188,68]].contains(&[p[0],p[1],p[2]]) && p[3]>0).count()
}
unsafe fn create_app(folder:&Path,open:bool,widgets:&[island::Widget])->HWND {
    assert!(folder.join("state-v1.dpapi").is_file(),"missing synthetic fixture {}",folder.display());
    create_window(folder,open,widgets)
}
unsafe fn create_window(folder:&Path,open:bool,widgets:&[island::Widget])->HWND{
    create_window_with_records(folder,open,widgets,None)
}
unsafe fn create_window_with_records(folder:&Path,open:bool,widgets:&[island::Widget],seed:Option<storage::Records>)->HWND{
    let name=wide(CLASS);let inst=GetModuleHandleW(null());
    let class=WNDCLASSW{lpfnWndProc:Some(window_proc),hInstance:inst,lpszClassName:name.as_ptr(),..Default::default()};
    RegisterClassW(&class);
    let hwnd=CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_COMPOSITED,name.as_ptr(),wide("Isolated Buddy visual capture").as_ptr(),
        WS_POPUP|WS_CLIPCHILDREN,0,0,840,300,null_mut(),null_mut(),inst,null());
    assert!(!hwnd.is_null());
    let mut ui=match seed{
        Some(records)=>Ui::from_records(TypedWindow(hwnd),folder.to_owned(),true,records,None),
        None=>Ui::new(TypedWindow(hwnd),folder.to_owned(),true),
    }.unwrap();
    assert!(ui.read_error.is_none(),"fixture unreadable {:?}",ui.read_error);
    ui.expanded=open;ui.zoom=ui::slider::interface_scale(&ui);
    ui.apply_appearance();
    let layout=island::Layout::sized(RECT{left:0,top:0,right:1920,bottom:1080},96,ui.zoom,island::Placement::Center,300,widgets,ui.compact_size(),island::Widget::default_height);
    let host=layout.host;island::configure(layout,open);island::request(open,true);
    SetWindowPos(hwnd,null_mut(),host.left,host.top,host.right-host.left,host.bottom-host.top,SWP_NOZORDER|SWP_NOACTIVATE);
    island::apply_region(hwnd,&island::frame());
    ui.apply_appearance();ui.reorder_navigation();ui.navigate("home");ui.layout();
    WINDOW.with(|cell|*cell.borrow_mut()=Some(ui));
    ShowWindow(hwnd,SW_SHOWNOACTIVATE);
    with_ui(side_widgets::sync);
    hwnd
}
unsafe fn close_app(hwnd:HWND){
    DestroyWindow(hwnd);WINDOW.with(|slot|{slot.borrow_mut().take();});
}
fn save(folder:&Path,name:&str,pixels:&RgbaImage) {
    let file=folder.join(format!("{name}.png"));pixels.save(&file).unwrap();
    println!("{} {}x{} {} bytes, {} fixture pixels",file.display(),pixels.width(),pixels.height(),fs::metadata(&file).unwrap().len(),fixture_pixels(pixels));
}
fn seed_profiles(folder:&Path) {
    use sha2::{Digest,Sha256};
    let pixels=image::RgbImage::from_fn(112,42,|x,_|{
        image::Rgb(if x<40{[250u8,103,81]}else if x<72{[16,171,168]}else{[239,188,68]})
    });
    let mut png=std::io::Cursor::new(Vec::new());pixels.write_to(&mut png,image::ImageFormat::Png).unwrap();
    let id=format!("{:x}",Sha256::digest(png.get_ref()));
    let row=|fields:&[&str]|fields.iter().map(|v|v.to_string()).collect::<Vec<String>>();
    for name in ["empty","image","scaled","cards","clip"]{
        let profile=folder.join(format!("fixture-{name}"));
        let mut data=storage::Records::new();
        let zoom=if name=="scaled"{"150"}else{"100"};
        let mut settings=vec![row(&["theme","light"]),row(&["scale",zoom]),row(&["open","hover"])];
        if name!="empty" {
            let clip=row(&["image",&id,"123","0","112","42"]);
            data.insert("notes".into(),vec![row(&["example","Project sketch","Before the image. After the image.","0","1770000000","","1770000000",&id])]);
            data.insert("clipboard".into(),vec![clip.clone()]);
            data.insert(inline_images::offset_key("example"),vec![row(&["18"])]);
            if name=="clip"{data.insert("clipboard_widget".into(),vec![clip]);}
            if name=="cards"{settings.extend([row(&["watchWidget","on"]),row(&["pomWidget","on"]),row(&["noteWidget","example"])]);}
            storage::write_protected(&profile.join("images").join(format!("{id}.dpapi")),png.get_ref()).unwrap();
        }
        data.insert("settings".into(),settings);storage::save(&profile,&data).unwrap();
    }
}
#[test]
#[ignore="opt-in visual capture; run alone with BUDDY_UI_CAPTURE_DIR on a private Windows station"]
fn capture_real_workspaces_and_cards() {
    // A signed-out Windows service can read pre-seeded synthetic fixtures.
    // In a signed-in session, create disposable fixtures with production DPAPI.
    let supplied=env::var_os("BUDDY_ISLAND_FIXTURES").map(PathBuf::from);
    let fixtures=supplied.clone().unwrap_or_else(||env::temp_dir().join(format!("Buddy-island-capture-{}-{}",std::process::id(),core::now())));
    if supplied.is_none(){seed_profiles(&fixtures);}
    let output=PathBuf::from(env::var_os("BUDDY_UI_CAPTURE_DIR").expect("BUDDY_UI_CAPTURE_DIR"));
    fs::create_dir_all(&output).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let empty=create_app(&fixtures.join("fixture-empty"),true,&[]);
        let home=render(empty,island::frame().body);save(&output,"home-empty",&home);
        with_ui(|u|u.navigate("notes"));
        let notes=render(empty,island::frame().body);save(&output,"notes-empty",&notes);
        SendMessageW(GetDlgItem(empty,181),BM_CLICK,0,0);
        with_ui(|u|assert_eq!(u.page,"widgets","Widgets header command opens its workspace"));
        let viewport=GetDlgItem(empty,1900);assert!(!viewport.is_null());
        assert_ne!(GetWindowLongW(viewport,GWL_STYLE) as u32&WS_VISIBLE,0);
        assert!(!GetDlgItem(viewport,1901).is_null() && !GetDlgItem(viewport,1920).is_null());
        let widgets=render(empty,island::frame().body);save(&output,"widgets-expanded",&widgets);
        assert!(ink(&widgets,39,94,220,40)>40,"Side widgets title and description");
        assert!(ink(&widgets,39,205,120,48)>65,"Pomodoro time");
        assert!(ink(&widgets,425,205,152,48)>65,"Stopwatch time");
        SendMessageW(viewport,WM_VSCROLL,SB_PAGEDOWN as _,0);
        let scrolled=render(empty,island::frame().body);save(&output,"widgets-scrolled",&scrolled);
        assert_ne!(widgets.as_raw(),scrolled.as_raw(),"scroll reveals controls below timers");
        with_ui(|u|{u.expanded=false;island::request(false,true);island::apply_region(empty,&island::frame());u.layout();});
        let compact=render(empty,island::frame().body);save(&output,"compact",&compact);
        close_app(empty);
        let mut images=Vec::new();
        for (fixture,name) in [("image","inline-image"),("scaled","inline-scaled")]{
            let hwnd=create_app(&fixtures.join(format!("fixture-{fixture}")),true,&[]);
            with_ui(|u|u.navigate("notes"));
            let frame=render(hwnd,island::frame().body);save(&output,name,&frame);images.push(frame);
            if fixture=="image"{
                with_ui(|u|{u.navigate("clipboard");u.select_row(0);u.run_action("select");});
                let clip=render(hwnd,island::frame().body);save(&output,"clipboard-image",&clip);images.push(clip);
            }
            close_app(hwnd);
        }
        for (fixture,kinds) in [
            ("cards",vec![island::Widget::Focus,island::Widget::Stopwatch,island::Widget::Note]),
            ("clip",vec![island::Widget::Clipboard]),
        ]{
            let hwnd=create_app(&fixtures.join(format!("fixture-{fixture}")),false,&kinds);
            let strip=FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null());
            assert!(!strip.is_null());
            let mut client=RECT::default();GetClientRect(strip,&mut client);
            let cards=render(strip,client);save(&output,&format!("side-{fixture}"),&cards);
            assert!(ink(&cards,10,5,cards.width()-20,90)>80,"native side titles, times and actions");
            close_app(hwnd);
        }
        assert_eq!(home.dimensions(),(840,300));assert!(compact.width()<346);assert_eq!(compact.height(),40);
        assert!(ink(&home,350,0,140,44)>30,"native header");
        assert!(ink(&home,155,54,527,24)>70,"native workspace navigation controls");
        assert!(ink(&home,340,170,155,90)>25,"native home action inside card");
        assert!(ink(&notes,37,164,194,95)>70,"native Notes empty state");
        assert!(ink(&compact,8,3,compact.width()-16,35)>20,"compact clock");
        assert_eq!(images[2].dimensions(),(1260,450));
        for im in images{assert!(fixture_pixels(&im)>=120,"saved image colors in native frame {:?}",im.dimensions());}
    });
    if supplied.is_none(){fs::remove_dir_all(fixtures).unwrap();}
}

#[test]
#[ignore="captures the collapsed window and its controls on a private Windows desktop"]
fn compact_island_has_no_painted_border(){
    let root=env::temp_dir().join(format!("Buddy-compact-edge-{}-{}",std::process::id(),core::now()));
    workspace::with_private_test_desktop(||unsafe{
        for theme in ["light","dark"]{
            for zoom in ["75","80","85","90","95","100","150"]{
                let folder=root.join(format!("{theme}-{zoom}"));
                let mut records=storage::Records::new();
                let reduce_motion=if zoom=="100"{"off"}else{"on"};
                records.insert("settings".into(),[["theme",theme],["scale",zoom],["motion",reduce_motion]]
                    .map(|row|row.map(str::to_owned).to_vec()).to_vec());
                storage::save(&folder,&records).unwrap();
                let hwnd=create_app(&folder,false,&[]);
                let bg=read_ui(|u|u.appearance.0).unwrap();
                let face=Rgba([bg as u8,(bg>>8) as u8,(bg>>16) as u8,255]);
                let check=||{
                    let body=island::frame().body;
                    for children in [false,true]{
                        let image=render_layers(hwnd,body,children);
                        let (w,h)=image.dimensions();
                        assert_eq!(image[(0,0)],face,"square top corner in {theme} at {zoom}%");
                        assert_eq!(image[(0,h-1)][3],0,"rounded bottom corner");
                        for (x,y,pixel) in image.enumerate_pixels(){
                            if pixel[3]!=0 && (x<h/3 || x>=w-h/3 || y<2 || y>=h-2){
                                assert_eq!(*pixel,face,"compact edge at ({x},{y}) in {theme} at {zoom}% with children={children}");
                            }
                        }
                    }
                };
                let settle=|open| {
                    with_ui(|u|shell::expand(u,open));
                    if island::frame().animating{
                        with_ui(|u|shell::capture_transition_at(u,std::time::Duration::from_millis(300)));
                    }
                    assert!(!island::frame().animating && island::frame().expanded==open);
                };
                check();
                settle(true);
                let open=render_layers(hwnd,island::frame().body,false);
                assert_ne!(open[(open.width()/2,open.height()-1)],face,"expanded edge");
                settle(false);
                check();
                if let Some(output)=env::var_os("BUDDY_UI_CAPTURE_DIR"){
                    save(Path::new(&output),&format!("compact-{theme}-{zoom}"),&render(hwnd,island::frame().body));
                }
                close_app(hwnd);
            }
        }
    });
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore="opt-in transition capture; uses the same private profile and desktop as the endpoint captures"]
fn note_image_fades_with_the_workspace_during_island_motion(){
    use std::time::Duration;
    let supplied=env::var_os("BUDDY_ISLAND_FIXTURES").map(PathBuf::from);
    let fixtures=supplied.clone().unwrap_or_else(||env::temp_dir().join(format!("Buddy-motion-capture-{}-{}",std::process::id(),core::now())));
    if supplied.is_none(){seed_profiles(&fixtures);}
    let output=PathBuf::from(env::var_os("BUDDY_UI_CAPTURE_DIR").expect("BUDDY_UI_CAPTURE_DIR"));
    fs::create_dir_all(&output).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_app(&fixtures.join("fixture-image"),true,&[]);
        with_ui(|ui|{
            assert!(!shell::reduce_motion(ui),"this visual capture requires Windows client animations on its test station");
            ui.navigate("notes");
        });
        let open=render(hwnd,island::frame().body);
        let red=[250,103,81];
        let mut background=0;
        with_ui(|ui|background=ui.appearance.0);
        let paper=[background as u8,(background>>8) as u8,(background>>16) as u8];
        let anchors:Vec<_>=open.enumerate_pixels().filter_map(|(x,y,pixel)|
            (pixel.0[..3]==red).then_some((x,y))).collect();
        assert!(anchors.len()>100,"fixture image must be visible at the open endpoint");
        with_ui(|ui|{shell::expand(ui,false);shell::capture_transition_at(ui,Duration::from_millis(240));});
        with_ui(|ui|shell::expand(ui,true));
        for elapsed in [24,82,160,240]{
            with_ui(|ui|shell::capture_transition_at(ui,Duration::from_millis(elapsed)));
            let frame=island::frame();
            let image=render(hwnd,frame.body);
            save(&output,&format!("motion-note-open-{elapsed:03}ms"),&image);
            assert!(ink(&image,image.width()/3,0,image.width()/3,35)>12,"persistent clock at {elapsed} ms");
            if elapsed!=82{continue}
            assert!(frame.body_alpha>0.1 && frame.body_alpha<0.9);
            let dx=(frame.body.left+frame.body.right-frame.expanded_body.left-frame.expanded_body.right)/2
                +frame.expanded_body.left-frame.body.left;
            let expected=std::array::from_fn::<_,3,_>(|i|paper[i] as f32+(red[i] as f32-paper[i] as f32)*frame.body_alpha);
            let mut checked=0;let mut matching=0;
            for &(x,y) in &anchors{
                let x=x as i32+dx;
                if x<9 || x>=image.width() as i32-9 || y+12>=image.height(){continue}
                checked+=1;
                let pixel=image.get_pixel(x as u32,y);
                if (0..3).all(|i|(pixel[i] as f32-expected[i]).abs()<6.0){matching+=1;}
            }
            assert!(checked>100 && matching*100>checked*90,
                "{matching}/{checked} inline image pixels follow the body opacity");
        }
        close_app(hwnd);
    });
    if supplied.is_none(){fs::remove_dir_all(fixtures).unwrap();}
}

#[path="ui/scroll_tests.rs"]
mod scroll_tests;

#[test]
#[ignore="live Win32 animation and focus on a private desktop"]
fn opening_tab_click_and_reversal_preserve_visible_targets(){
    use std::time::Duration;
    let supplied=env::var_os("BUDDY_ISLAND_FIXTURES").map(PathBuf::from);
    let fixtures=supplied.clone().unwrap_or_else(||env::temp_dir().join(format!("Buddy-animation-input-{}-{}",std::process::id(),core::now())));
    if supplied.is_none(){seed_profiles(&fixtures);}
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_app(&fixtures.join("fixture-empty"),false,&[]);
        // SetWindowText, ShowWindow and focus changes synchronously ask the
        // parent for brushes while navigation still holds the mutable Ui.
        with_ui(|ui|{
            let dc=CreateCompatibleDC(null_mut());
            for theme in ["dark","light"]{
                core::set(ui,"theme",theme);
                ui.apply_appearance();
                for (message,child,color) in [
                    (WM_CTLCOLORBTN,GetDlgItem(hwnd,170),ui.appearance.0),
                    (WM_CTLCOLORSTATIC,ui.hwnd.0,ui.appearance.0),
                    (WM_CTLCOLOREDIT,ui.input_box,chrome::control(ui.appearance)),
                ]{
                    assert_eq!(SendMessageW(hwnd,message,dc as usize,child as isize),GetStockObject(DC_BRUSH) as isize);
                    assert_eq!(GetBkColor(dc),color,"workspace brush during a {theme} navigation");
                }
            }
            DeleteDC(dc);
        });
        assert!(GetDlgItem(hwnd,108).is_null());
        let bell_bounds=||read_ui(|u|u.motion_tool_bounds(&island::frame())[0].1).unwrap();
        let screen_left=||{let r=bell_bounds();let mut p=POINT{x:r.left,y:r.top};ClientToScreen(hwnd,&mut p);p.x};
        with_ui(|u|shell::expand(u,true));

        with_ui(|u|shell::capture_transition_at(u,Duration::from_millis(95)));
        let bell=screen_left();
        let r=bell_bounds();let x=(r.left+r.right)/2;let y=(r.top+r.bottom)/2;
        let bell_point=((y as u16 as usize)<<16 | x as u16 as usize) as isize;
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,bell_point);
        assert_eq!(NAV_PRESS.get(),GetDlgItem(hwnd,180),"the painted bell has a matching live target");
        SendMessageW(hwnd,WM_CANCELMODE,0,0);
        with_ui(|u|shell::expand(u,false));
        assert_eq!(screen_left(),bell,"reversing from opening preserves the displayed bell position");
        with_ui(|u|shell::expand(u,true));
        assert_eq!(screen_left(),bell,"reversing from closing preserves the displayed bell position");

        let tab=GetDlgItem(hwnd,173);let mut rc=RECT::default();GetWindowRect(tab,&mut rc);
        let mut point=POINT{x:(rc.left+rc.right)/2,y:(rc.top+rc.bottom)/2};
        ScreenToClient(hwnd,&mut point);point.x+=island::frame().workspace_offset();
        let at=((point.y as u16 as usize)<<16 | point.x as u16 as usize) as isize;
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,at);
        SendMessageW(hwnd,WM_LBUTTONUP,0,0);
        assert!(NAV_PRESS.get().is_null());
        with_ui(|ui|assert_eq!(ui.pending_page,None,"dragging off cancels the click"));

        SendMessageW(hwnd,WM_LBUTTONDOWN,1,at);
        SendMessageW(hwnd,WM_LBUTTONUP,0,at);
        with_ui(|ui|{
            assert_eq!((ui.page,ui.pending_page),("home",Some("notes")));
            assert!(island::frame().animating,"a tab click does not interrupt the opening");
        });
        SendMessageW(GetDlgItem(hwnd,171),BM_CLICK,0,0);
        with_ui(|ui|assert_eq!(ui.pending_page,Some("quick"),"the latest click wins"));
        SendMessageW(GetDlgItem(hwnd,170),BM_CLICK,0,0);
        with_ui(|ui|assert_eq!(ui.pending_page,None,"returning to the active page cancels the request"));
        SendMessageW(tab,BM_CLICK,0,0);
        with_ui(|ui|{shell::expand(ui,false);shell::expand(ui,true);});
        SendMessageW(hwnd,shell::COMMIT_PAGE,0,0);
        with_ui(|ui|assert_eq!((ui.page,ui.pending_page),("home",None),"a stale timer cannot resurrect a canceled navigation"));
        SendMessageW(tab,BM_CLICK,0,0);
        with_ui(|ui|shell::capture_transition_at(ui,Duration::from_millis(240)));
        assert!(!island::frame().animating);
        with_ui(|ui|assert_eq!(ui.page,"home","first present the settled surface"));
        SendMessageW(hwnd,shell::COMMIT_PAGE,0,0);
        with_ui(|ui|assert_eq!((ui.page,ui.pending_page),("notes",None)));
        motion_surface::assert_settled_note_covers_compact_buffer(hwnd);
        let assert_live=||{
            assert!(!motion_surface::active(hwnd));
            assert!(!motion_surface::bitmap_allocated(),"release the transient compositor bitmap");
            assert_eq!(GetWindowLongW(hwnd,GWL_EXSTYLE) as u32 & WS_EX_LAYERED,0);
            assert!(!workspace_masked(),"live children regain their original regions");
        };
        assert_live();
        let header=island::frame().body;
        let x=(header.left+header.right)/2;
        let point=(16usize<<16 | x as usize) as isize;
        with_ui(|ui|shell::expand(ui,false));
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,point);
        assert_eq!(GetCapture(),hwnd,"closing header owns the entire press");
        with_ui(|ui|shell::capture_transition_at(ui,Duration::from_millis(240)));
        let frame=island::frame();
        assert!(!frame.expanded && !frame.animating,"the close must reach its compact endpoint");
        let compact=GetDlgItem(hwnd,ui::COMPACT as i32);
        assert!(!compact.is_null());
        assert_eq!(GetParent(compact),hwnd);
        assert_eq!(GetDlgCtrlID(compact),ui::COMPACT as i32);
        let mut class=[0u16;32];let len=GetClassNameW(compact,class.as_mut_ptr(),class.len()as i32);
        assert_eq!(String::from_utf16_lossy(&class[..len as usize]).to_lowercase(),"button");
        let styles=GetWindowLongW(compact,GWL_STYLE) as u32;
        assert_ne!(styles&WS_VISIBLE,0,"compact button style {styles:#x}, parent {:#x}",GetWindowLongW(hwnd,GWL_STYLE));
        let mut bounds=RECT::default();assert_ne!(GetWindowRect(compact,&mut bounds),0);
        let mut at=POINT{x,y:16};ClientToScreen(hwnd,&mut at);
        assert!(at.x>=bounds.left && at.x<bounds.right && at.y>=bounds.top && at.y<bounds.bottom);
        assert_eq!(ChildWindowFromPointEx(hwnd,POINT{x,y:16},CWP_SKIPINVISIBLE|CWP_SKIPDISABLED),compact);

        SendMessageW(hwnd,WM_LBUTTONUP,0,point);
        assert!(read_ui(|u|u.expanded).unwrap(),"release after compact controls appear reopens");
        with_ui(|ui|shell::capture_transition_at(ui,Duration::from_millis(240)));
        with_ui(|ui|shell::expand(ui,false));
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,point);
        SendMessageW(hwnd,WM_MOUSEMOVE,1,point+24);
        SendMessageW(hwnd,WM_LBUTTONUP,0,point);
        assert!(!read_ui(|u|u.expanded).unwrap(),"dragging and returning does not reopen");
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,point);
        SendMessageW(hwnd,WM_CANCELMODE,0,0);
        SendMessageW(hwnd,WM_LBUTTONUP,0,point);
        assert!(!read_ui(|u|u.expanded).unwrap(),"a cancelled press does not reopen");
        with_ui(|ui|{
            core::set(ui,"motion","on");
            shell::motion_setting_changed(ui);
        });
        assert!(!island::needs_tick());
        assert_live();
        with_ui(|ui|shell::expand(ui,true));
        assert!(!island::needs_tick());
        assert_live();
        close_app(hwnd);
        assert!(!motion_surface::active(hwnd));
        assert!(!motion_surface::bitmap_allocated());
    });
    if supplied.is_none(){fs::remove_dir_all(fixtures).unwrap();}
}

#[test]
#[ignore="checks first-frame rich note colors in real app and widget windows on a private Windows station"]
fn rich_note_uses_theme_on_first_workspace_and_widget_frame(){
    use windows::Win32::UI::Controls::RichEdit::{EM_CANREDO,EM_GETSCROLLPOS,EM_REDO,EM_STOPGROUPTYPING};
    let temp=env::temp_dir().join(format!("Buddy-rich-note-frame-{}-{}",std::process::id(),core::now()));
    let profile=temp.join("fixture-image");fs::create_dir_all(profile.join("images")).unwrap();
    if let Some(source)=env::var_os("BUDDY_ISLAND_FIXTURES"){
        let source=PathBuf::from(source).join("fixture-image");
        fs::copy(source.join("state-v1.dpapi"),profile.join("state-v1.dpapi")).unwrap();
        for file in fs::read_dir(source.join("images")).unwrap().map(Result::unwrap){
            fs::copy(file.path(),profile.join("images").join(file.file_name())).unwrap();
        }
    }else{seed_profiles(&temp);}
    workspace::with_private_test_desktop(||unsafe{
        let widgets=[island::Widget::Note];
        let hwnd=create_app(&profile,true,&widgets);
        let rtf=r"{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}{\colortbl ;\red0\green105\blue109;}\f0\fs20 {\b\fs30\cf1 Map palette}\par\par Sea glass marks the trail. Navy is for place names.\par Base map: https://www.openstreetmap.org\par}";
        with_ui(|ui|{
            let image=ui.records["clipboard"][0][1].clone();
            let mut note=["map","Coastal trail guide","Map palette\n\nSea glass marks the trail. Navy is for place names.\nBase map: https://www.openstreetmap.org","1","1","","1"].map(str::to_owned).to_vec();
            note.push(image);
            ui.records.insert("notes".into(),vec![note]);
            ui.records.insert(inline_images::offset_key("map"),vec![vec!["12".into()]]);
            ui.records.insert(inline_images::format_key("map"),vec![vec![rtf.into()]]);
            core::set(ui,"noteWidget","map");core::set(ui,"motion","off");
        });
        let mut saved_stamp=String::from("1");
        for (name,theme) in [("dark","dark"),("light","light"),("reopened","dark")]{
            for opened in [true,false]{
                let mut ink=0;
                with_ui(|ui|{
                    core::set(ui,"theme",theme);
                    let layout=island::Layout::new(RECT{left:0,top:0,right:1920,bottom:1080},96,100,island::Placement::Center,376,&widgets);
                    let h=layout.host;SetWindowPos(hwnd,null_mut(),h.left,h.top,h.right-h.left,h.bottom-h.top,SWP_NOACTIVATE|SWP_NOZORDER);
                    ui.expanded=opened;island::configure(layout,opened);island::request(opened,true);
                    island::apply_region(hwnd,&island::frame());ui.apply_appearance();
                    ui.active_note=Some("map".into());ui.navigate(if opened{"notes"}else{"home"});ui.layout();side_widgets::sync(ui);
                    ink=ui.appearance.2;
                });
                let target=if opened{hwnd}else{FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null())};
                assert!(!target.is_null());let mut area=island::frame().body;if !opened{GetClientRect(target,&mut area);}
                // Capture immediately, before pumping messages or asking the native
                // editor to measure any characters. Both can mask a stale OLE layout.
                let frame=render(target,area);
                with_ui(|ui|{
                    assert!(!ui.dirty_note,"temporary paint marked the note dirty in {name}");
                    assert_eq!(ui.records["notes"][0][6],saved_stamp,"repainting changed the note timestamp in {name}");
                });
                let surface=if opened{"workspace"}else{"widget"};
                if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){
                    let dir=PathBuf::from(dir);fs::create_dir_all(&dir).unwrap();
                    save(&dir,&format!("rich-{name}-{surface}"),&frame);
                }
                assert!(fixture_pixels(&frame)>120,"inline image on {name} {surface}");
                let parent=if opened{hwnd}else{FindWindowExW(target,null_mut(),wide("BuddyRustSideCard").as_ptr(),null())};
                let edit=GetDlgItem(parent,inline_images::NOTE_EDITOR as i32);assert!(!edit.is_null());
                let mut point=POINT::default();
                SendMessageW(edit,0xd6,&mut point as *mut _ as _,14); // EM_POSFROMCHAR, first ordinary text after image.
                MapWindowPoints(edit,target,&mut point,1);
                let (x,y)=((point.x-area.left).max(0)as u32,(point.y-area.top).max(0)as u32);
                let rgb=ink.to_le_bytes();
                let pixels=image::imageops::crop_imm(&frame,x,y,150.min(frame.width()-x),16.min(frame.height()-y)).pixels()
                    .filter(|(_,_,p)|p[3]>0 && (0..3).all(|ch|p[ch].abs_diff(rgb[ch])<35)).count();
                assert!(pixels>30,"{name} {surface}: only {pixels} body pixels with theme ink {ink:#x} at {x},{y}");
                if name!="reopened"{continue}

                {
                    use windows::Win32::UI::Controls::RichEdit::*;
                    use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
                    let original=ui::window_text(edit,4096);
                    let rtf=br#"{\rtf1\ansi\deff0{\fonttbl{\f0 Courier New;}}{\colortbl;\red0\green0\blue0;}\f0\fs56\cf1\highlight1 {\b Bold} {\field{\*\fldinst HYPERLINK "https://example.test/guide"}{\fldrslt Guide}}}"#;
                    inline_images::fixture_clipboard(edit,RegisterClipboardFormatW(wide("Rich Text Format").as_ptr()),rtf);
                    SendMessageW(edit,0xb1,3,6);
                    SendMessageW(edit,WM_PASTE,0,0);
                    assert!(ui::window_text(edit,4096).contains("Bold Guide (https://example.test/guide)"));
                    let style=|cp:usize|{
                        SendMessageW(edit,0xb1,cp,(cp+1) as _);
                        let mut fmt=CHARFORMAT2W::default();fmt.Base.cbSize=std::mem::size_of::<CHARFORMAT2W>() as _;
                        SendMessageW(edit,EM_GETCHARFORMAT,SCF_SELECTION as _,&mut fmt as *mut _ as _);
                        fmt.Base
                    };
                    let pasted=style(4);
                    assert!(pasted.dwEffects.contains(CFE_AUTOCOLOR|CFE_AUTOBACKCOLOR|CFE_BOLD));
                    assert_eq!(pasted.yHeight,if opened{150}else{195},"{surface} body size");
                    assert_eq!(style(1).yHeight,300,"earlier heading keeps its font size");
                    assert!(style(20).dwEffects.contains(CFE_LINK),"pasted URL detected in {surface}");
                    assert_ne!(SendMessageW(edit,WM_UNDO,0,0),0);
                    assert_eq!(ui::window_text(edit,4096),original,"single undo restores {surface} selection");
                }
                let marker=if opened{'Ω'}else{'Ψ'};
                let editor_view=||{
                    let (mut a,mut b)=(0u32,0u32);SendMessageW(edit,0xb0,&mut a as *mut _ as _,&mut b as *mut _ as _);
                    let mut scroll=POINT::default();SendMessageW(edit,EM_GETSCROLLPOS,0,&mut scroll as *mut _ as _);
                    (a,b,scroll.x,scroll.y)
                };
                let repaint=|theme:&str|{
                    with_ui(|ui|{core::set(ui,"theme",theme);ui.apply_appearance();ui.layout();side_widgets::sync(ui);});
                    let _=render(target,area);
                };
                SendMessageW(edit,0xb1,34,34); // place caret inside the ordinary text
                SendMessageW(edit,WM_CHAR,marker as usize,1);SendMessageW(edit,EM_STOPGROUPTYPING,0,0);
                assert!(ui::window_text(edit,4096).contains(marker),"typing works in {surface}");
                let before=editor_view();repaint("light");
                assert_eq!(before,editor_view(),"theme repaint moved the selection or scroll in {surface}");
                assert_ne!(SendMessageW(edit,0xc6,0,0),0,"typing has undo in {surface}");
                assert_ne!(SendMessageW(edit,0xc7,0,0),0,"native EM_UNDO in {surface}");
                assert!(!ui::window_text(edit,4096).contains(marker),"first undo removes the typed character in {surface}");
                let before=editor_view();repaint("dark");
                assert_eq!(before,editor_view(),"repaint after undo moved the selection or scroll in {surface}");
                assert_ne!(SendMessageW(edit,EM_CANREDO,0,0),0,"redo survives theme repaint in {surface}");
                SendMessageW(edit,EM_REDO,0,0);
                assert!(ui::window_text(edit,4096).contains(marker),"redo restores the character in {surface}");
                with_ui(|ui|{
                    if opened{assert!(ui.dirty_note);core::save_note(ui).unwrap();}else{side_widgets::flush(ui).unwrap();}
                    assert!(ui.records["notes"][0][2].contains(marker),"save actual {surface} edit");
                    let stamp=ui.records["notes"][0][6].clone();assert_ne!(stamp,saved_stamp,"timestamp of actual {surface} edit");
                    saved_stamp=stamp;
                });
            }
        }
        close_app(hwnd);
    });
    fs::remove_dir_all(temp).unwrap();
}

#[test]
#[ignore="real rich editor and encrypted fixture; run on a private Windows desktop"]
fn opening_pinned_note_preserves_both_editors() {
    let root=env::temp_dir().join(format!("Buddy-pinned-note-{}-{}",std::process::id(),core::now()));
    let fixtures=if let Some(supplied)=env::var_os("BUDDY_ISLAND_FIXTURES"){PathBuf::from(supplied)}
        else{seed_profiles(&root);root.clone()};
    let source=fixtures.join("fixture-cards");
    let profile=root.join("copy");
    fs::create_dir_all(profile.join("images")).unwrap();
    fs::copy(source.join("state-v1.dpapi"),profile.join("state-v1.dpapi")).unwrap();
    for item in fs::read_dir(source.join("images")).unwrap(){
        let item=item.unwrap();fs::copy(item.path(),profile.join("images").join(item.file_name())).unwrap();
    }
    workspace::with_private_test_desktop(||unsafe{
        let h=create_app(&profile,false,&[island::Widget::Note]);
        with_ui(|u|{
            u.records.get_mut("notes").unwrap().push(["other","Original title","Other body","0","0","","0"].map(String::from).to_vec());
            u.active_note=Some("other".to_owned());
            u.navigate("notes");
            u.search="Nothing should match this filter".into();
            core::note_rows(u);
            assert!(u.note_ids.is_empty());
            u.set_input("Main draft");u.set_detail("Unsaved main body");u.dirty_note=true;
            u.read_error=Some("Synthetic save failure".into());
        });
        let strip=FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null());
        let card=FindWindowExW(strip,null_mut(),wide("BuddyRustSideCard").as_ptr(),null());
        let click=||{
            SendMessageW(card,WM_COMMAND,401,GetDlgItem(card,401)as _);
            SendMessageW(h,side_widgets::MESSAGE,0,0);
        };
        assert!(!card.is_null());
        SetWindowTextW(GetDlgItem(card,411),wide("Fresh widget draft").as_ptr());
        click();
        with_ui(|u|{
            assert!(!u.expanded);assert!(u.dirty_note);assert_eq!(u.active_note.as_deref(),Some("other"));
            assert!(!u.search.is_empty());assert_eq!(u.records["notes"].iter().find(|n|n[0]=="other").unwrap()[1],"Original title");
            u.read_error=None;
        });
        click();
        // A cold pinned-note request can now paint its first movement before
        // loading Rich Edit. Drive the real timer and posted destination message.
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(3);
        while read_ui(|u|u.pending_widget_note.is_some())==Some(true){
            assert!(std::time::Instant::now()<deadline,"pinned note did not finish loading");
            SendMessageW(h,WM_TIMER,shell::MOTION_TIMER,0);
            let mut message=MSG::default();
            if PeekMessageW(&mut message,h,shell::OPEN_WIDGET_NOTE,shell::OPEN_WIDGET_NOTE,PM_REMOVE)!=0{
                DispatchMessageW(&message);
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        with_ui(|u|{
            assert!(u.expanded);assert!(u.search.is_empty());assert_eq!(u.active_note.as_deref(),Some("example"));
            assert_eq!(u.input(),"Fresh widget draft");
            let (body,pictures)=u.images.contents().unwrap();
            assert!(body.contains("After the image"));assert_eq!(pictures.len(),1);
            shell::capture_transition_at(u,std::time::Duration::from_millis(1600));
            assert_ne!(GetWindowLongW(u.images.editor,GWL_STYLE) as u32 & WS_VISIBLE,0);
            let notes=&u.records["notes"];
            let other=notes.iter().find(|r|r[0]=="other").unwrap();
            assert_eq!((other[1].as_str(),other[2].as_str()),("Main draft","Unsaved main body"));
            assert_eq!(notes.iter().find(|r|r[0]=="example").unwrap()[1],"Fresh widget draft");
        });
        let pixels=render(h,island::frame().body);
        let image_pixels=fixture_pixels(&pixels);
        if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){save(&PathBuf::from(dir),"pinned-note-open",&pixels);}
        assert!(image_pixels>200,"the reopened inline image must paint in the main workspace, found {image_pixels} fixture pixels");
        note_preview::clear();
        with_ui(|u|{
            // Force the transition even when the private station itself has
            // client animations disabled. The newly saved RichEdit is live.
            u.expanded=false;island::request(false,false);mask_workspace_for_animation(h,true);
            shell::capture_transition_at(u,std::time::Duration::from_millis(18));
        });
        assert!(read_ui(|u|note_preview::activate(u,"example")).unwrap(),
            "a newly saved note's closing image is reusable before even one background warm");
        note_preview::dismiss();
        with_ui(|u|{
            let editor=u.images.editor;let mut from=0u32;let mut to=0u32;
            SendMessageW(editor,0xb0,&mut from as *mut _ as usize,&mut to as *mut _ as isize);
            let changed=if from==0{1}else{0};SendMessageW(editor,0xb1,changed,changed as isize);
            assert!(!note_preview::can_cover_live_note(u),"changed rich-text selection invalidates the saved editor view");
            SendMessageW(editor,0xb1,from as usize,to as isize);
            let title=u.input();u.set_input("An independently replaced title");
            assert!(!note_preview::can_cover_live_note(u),"the protected note and displayed title must agree");
            u.set_input(&title);
        });
        with_ui(|u|shell::capture_transition_at(u,std::time::Duration::from_millis(300)));
        with_ui(|u|{
            u.records.get_mut("notes").unwrap().clear();u.active_note=None;u.navigate("notes");
            assert!(u.note_ids.is_empty()&&u.input().is_empty()&&u.detail().is_empty());
        });
        close_app(h);
    });
    let _=fs::remove_dir_all(root);
}

#[test]
#[ignore="render a read-only pinned preview on a separate native window thread"]
fn idle_pinned_preview_contains_the_actual_inline_art_and_rejects_edited_data(){
    let root=env::temp_dir().join(format!("Buddy-pinned-preview-{}-{}",std::process::id(),core::now()));
    let supplied=env::var_os("BUDDY_ISLAND_FIXTURES").map(PathBuf::from);
    let fixtures=supplied.as_ref().unwrap_or(&root);
    if supplied.is_none(){seed_profiles(fixtures);}
    workspace::with_private_test_desktop(||unsafe{
        let h=create_app(&fixtures.join("fixture-cards"),false,&[island::Widget::Note]);
        let wait_ready=||{
            read_ui(|u|note_preview::warm(u,"example"));
            let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
            while !read_ui(|u|note_preview::activate(u,"example")).unwrap(){
                assert!(std::time::Instant::now()<deadline,"native preview did not become ready");
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        };
        wait_ready();
        assert!(note_preview::fixture_colors()>220,"selected note image must paint in the preview");
        note_preview::dismiss();
        assert!(!note_preview::active());
        assert!(read_ui(|u|note_preview::activate(u,"example")).unwrap(),
            "reopening an unchanged note reuses its finished native preview immediately");

        // A freshly opened pinned note shows its tabs in the preview before
        // the native workspace HWNDs are visible. A press at those displayed
        // coordinates takes the same path as clicking the eventual button.
        let quick=GetDlgItem(h,171);
        assert_eq!(GetWindowLongW(quick,GWL_STYLE) as u32&WS_VISIBLE,0);
        with_ui(|u|{
            u.expanded=true;
            u.pending_widget_note=Some(side_widgets::WidgetOpen::Load("example".into()));
            island::request(true,false);
            island::sample_after(std::time::Duration::from_millis(120));
        });
        let frame=island::frame();
        let x=(frame.expanded_body.left+frame.expanded_body.right)/2-79+frame.workspace_offset();
        let y=frame.expanded_body.top+66;
        assert_eq!(read_ui(|u|u.visible_navigation_at(x,y)).flatten(),Some(quick));
        let point=((y as u16 as usize)<<16 | x as u16 as usize) as isize;
        SendMessageW(h,WM_LBUTTONDOWN,1,point);
        SendMessageW(h,WM_LBUTTONUP,0,point);
        assert_eq!(read_ui(|u|(u.pending_widget_note.is_some(),u.pending_page)),Some((false,Some("quick"))));
        assert!(!note_preview::active());
        with_ui(|u|{u.expanded=false;u.pending_page=None;island::request(false,true);});
        wait_ready();
        with_ui(|u|{
            u.records.get_mut("notes").unwrap()[0][2].push_str(" edited");
            note_preview::validate(u);
            assert!(!note_preview::active(),"drop the active pixels after editing the note");
            assert!(!note_preview::activate(u,"example"),"edited content must never use the previous pixels");
        });
        wait_ready();
        with_ui(|u|{
            u.locked=true;side_widgets::sync(u);
            assert!(!note_preview::active(),"locking discards the active note preview");
            assert!(!note_preview::activate(u,"example"),"locking also discards the reusable image");
        });
        close_app(h);
    });
    if supplied.is_none(){fs::remove_dir_all(root).unwrap();}
}

#[test]
#[ignore="measure repaint regions on a private Windows desktop"]
fn idle_and_note_autosave_leave_the_workspace_quiet() {
    unsafe extern "system" fn count_layouts(h:HWND,msg:u32,w:usize,l:isize,id:usize,data:usize)->isize{
        // Layout sends WM_SETFONT to these controls even when their size is unchanged.
        if msg==WM_SETFONT {
            let count=&*(data as *const Cell<u32>);
            count.set(count.get()+1);
        }
        if msg==WM_NCDESTROY {RemoveWindowSubclass(h,Some(count_layouts),id);}
        DefSubclassProc(h,msg,w,l)
    }
    let folder=env::temp_dir().join(format!("Buddy-repaint-{}-{}",std::process::id(),core::now()));
    storage::save(&folder,&storage::Records::new()).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let layouts=Cell::new(0u32);
        let h=create_app(&folder,true,&[]);
        with_ui(|u|{core::set(u,"center","custom");core::set(u,"custom","Static clock");u.navigate("notes");u.run_action("new");});
        let (editor,title,list)=read_ui(|u|(u.images.editor,u.input_box,u.list)).unwrap();
        assert_eq!(GetWindowLongW(list,GWL_STYLE) as u32 & WS_VISIBLE,0);
        SetFocus(editor);
        assert_ne!(SetWindowSubclass(title,Some(count_layouts),1,&layouts as *const _ as _),0);
        with_ui(|u|u.layout());
        assert!(layouts.replace(0)>0,"the probe must observe a full layout on this station");
        SendMessageW(editor,WM_CHAR,b'a' as _,0);
        SendMessageW(title,WM_TIMER,2805,0);
        assert_ne!(GetWindowLongW(list,GWL_STYLE) as u32 & WS_VISIBLE,0,"first save shows the sidebar row");
        SendMessageW(editor,WM_CHAR,b'b' as _,0);
        SendMessageW(title,WM_TIMER,2805,0);
        assert_eq!(storage::load(&folder).unwrap()["notes"][0][2],"ab");
        assert_eq!(GetFocus(),editor);
        assert_eq!(layouts.get(),0,"typing and autosave laid out the whole Notes workspace");
        let search=GetDlgItem(h,186);
        SetWindowTextW(search,wide("missing").as_ptr());
        assert_eq!(GetWindowLongW(list,GWL_STYLE) as u32 & WS_VISIBLE,0);
        SetWindowTextW(search,wide("ab").as_ptr());
        assert_ne!(GetWindowLongW(list,GWL_STYLE) as u32 & WS_VISIBLE,0);
        assert_eq!(layouts.get(),0,"filtering the list laid out the editor");
        SendMessageW(h,WM_TIMER,1,0);
        with_ui(|u|{
            assert!(u.header_damage().is_none(),"a settled header scheduled another repaint");
            core::set(u,"custom","New clock");
            let (target,area)=u.header_damage().expect("updated clock needs a repaint");
            assert_eq!(target,h);
            assert!(area.bottom<=island::frame().body.top+46);
            assert!(u.header_damage().is_none());
        });
        with_ui(|u|u.navigate("rewrite"));
        let back=GetDlgItem(h,3300);
        assert_ne!(SetWindowSubclass(back,Some(count_layouts),1,&layouts as *const _ as _),0);
        layouts.set(0);
        let source=GetDlgItem(h,3305);
        let submit=GetDlgItem(h,3302);
        SetFocus(source);SendMessageW(source,WM_CHAR,b'x' as _,0);
        assert_eq!(ui::window_text(source,20),"x");
        assert_eq!(read_ui(|u|u.detail()).unwrap(),"x","the native edit notified the backing model");
        assert_ne!(IsWindowEnabled(submit),0,"typing enabled Rewrite");
        SendMessageW(source,WM_CHAR,8,0);
        assert_eq!(IsWindowEnabled(submit),0);
        assert_eq!(layouts.get(),0,"typing in Rewrite laid out unrelated controls");
        with_ui(|u|u.navigate("ocr"));
        layouts.set(0);
        SetFocus(title);SendMessageW(title,WM_CHAR,b'x' as _,0);
        assert_ne!(IsWindowEnabled(submit),0);
        SendMessageW(title,WM_CHAR,8,0);
        assert_eq!(IsWindowEnabled(submit),0);
        assert_eq!(layouts.get(),0,"typing in OCR laid out unrelated controls");
        close_app(h);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="time a populated synthetic profile on a private Windows desktop"]
fn thousand_note_pinned_idle_and_autosave() {
    use std::time::{Duration, Instant};
    let profile=env::temp_dir().join(format!("Buddy-thousand-notes-{}-{}",std::process::id(),core::now()));
    let body="This is synthetic text for the pinned-note benchmark. ".repeat(20);
    let notes=(0..1000).map(|i|vec![format!("n{i}"),format!("Benchmark note {i}"),body.clone(),
        "0".into(),"1".into(),String::new(),"1".into()]).collect();
    let mut records=storage::Records::new();
    records.insert("notes".into(),notes);
    records.insert("settings".into(),vec![vec!["noteWidget".into(),"n999".into()]]);
    storage::save(&profile,&records).expect("benchmark needs Windows user encryption for its synthetic profile");
    drop(records);
    workspace::with_private_test_desktop(||unsafe{
        let h=create_app(&profile,false,&[island::Widget::Note]);
        with_ui(|u|{core::tick(u);shell::model_tick(u);});
        let deadline=Instant::now()+Duration::from_secs(60);
        while !read_ui(|u|note_preview::activate(u,"n999")).unwrap() {
            read_ui(|u|note_preview::warm(u,"n999"));
            assert!(Instant::now()<deadline,"pinned preview never became available");
            std::thread::sleep(Duration::from_millis(15));
        }
        let start=Instant::now();
        for _ in 0..300 { read_ui(|u|note_preview::warm(u,"n999")); }
        let preview=start.elapsed();
        let start=Instant::now();
        for _ in 0..300 { with_ui(|u|{core::tick(u);shell::model_tick(u);}); }
        println!("BUDDY_PERF notes=1000 ticks=300 preview_only_ms={:.3} compact_model_ms={:.3}",
            preview.as_secs_f64()*1000.0,start.elapsed().as_secs_f64()*1000.0);
        close_app(h);

        let h=create_app(&profile,true,&[]);
        with_ui(|u|{u.active_note=Some("n999".into());u.navigate("notes");});
        let mut expected=body;
        for sample in 0..12{
            // Send the edit message directly to this private RichEdit window.
            let editor=read_ui(|u|u.images.editor).unwrap();
            let start=Instant::now();
            const EM_SETSEL:u32=0xb1;
            const EM_REPLACESEL:u32=0xc2;
            SendMessageW(editor,EM_SETSEL,expected.len(),expected.len() as isize);
            SendMessageW(editor,EM_REPLACESEL,1,wide("x").as_ptr() as isize);
            let edit=start.elapsed();
            let start=Instant::now();
            with_ui(|u|core::save_note(u).unwrap());
            let autosave=start.elapsed();
            let start=Instant::now();
            with_ui(|u|core::save_note(u).unwrap());
            let unchanged=start.elapsed();
            expected.push('x');
            assert_eq!(storage::load(&profile).unwrap()["notes"][999][2],expected);
            println!("BUDDY_PERF sample={sample} edit_dispatch_ms={:.3} changed_save_ms={:.3} unchanged_save_ms={:.3}",
                edit.as_secs_f64()*1000.0,autosave.as_secs_f64()*1000.0,unchanged.as_secs_f64()*1000.0);
        }
        close_app(h);
    });
    fs::remove_dir_all(profile).unwrap();
}

#[test]
#[ignore="real native note rows, accessible button names and tooltips on an isolated Windows desktop"]
fn note_titles_and_header_tools_at_three_scales() {
    use windows_sys::Win32::UI::Controls::{TTM_GETTEXTW,TTF_IDISHWND,TTTOOLINFOW,TOOLTIPS_CLASSW};
    unsafe fn accessible_name(button:HWND)->String {
        use windows::{core::Interface,Win32::{System::Variant::VARIANT,UI::Accessibility::{AccessibleObjectFromWindow,IAccessible}}};
        let mut pointer=null_mut();
        AccessibleObjectFromWindow(TypedWindow(button),OBJID_CLIENT as u32,&IAccessible::IID,&mut pointer).unwrap();
        let provider=IAccessible::from_raw(pointer);
        assert_eq!(i32::try_from(&provider.get_accRole(&VARIANT::from(0i32)).unwrap()).unwrap(),43,"native push button");
        provider.get_accName(&VARIANT::from(0i32)).unwrap().to_string()
    }
    let supplied=env::var_os("BUDDY_ISLAND_FIXTURES").map(PathBuf::from);
    let fixtures=supplied.clone().unwrap_or_else(||env::temp_dir().join(format!("Buddy-readability-{}-{}",std::process::id(),core::now())));
    if supplied.is_none(){seed_profiles(&fixtures);}
    let output=env::var_os("BUDDY_UI_CAPTURE_DIR").map(PathBuf::from);
    if let Some(directory)=&output{fs::create_dir_all(directory).unwrap();}
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_app(&fixtures.join("fixture-image"),true,&[]);
        for zoom in [100,125,150] {
            with_ui(|u|{
                u.zoom=zoom;
                let layout=island::Layout::new(RECT{left:0,top:0,right:1920,bottom:1080},shell::dpi(hwnd),zoom,island::Placement::Center,376,&[]);
                let host=layout.host;
                island::configure(layout,true);island::request(true,true);
                SetWindowPos(hwnd,null_mut(),host.left,host.top,host.right-host.left,host.bottom-host.top,
                    SWP_NOZORDER|SWP_NOACTIVATE);
                island::apply_region(hwnd,&island::frame());
                u.apply_appearance();
                let notes=u.records.get_mut("notes").unwrap();
                notes[0][5]="1999999999000".into();
                notes[0][1]="Coastal field guide A".into();
                notes[0][3]="1".into();
                u.active_note=Some(notes[0][0].clone());
                u.navigate("notes");core::note_rows(u);u.layout();
            });
            let list=GetDlgItem(hwnd,ui::LIST as i32);
            let bounds=|h|{let mut r=RECT::default();assert_ne!(GetWindowRect(h,&mut r),0);r};
            let title=bounds(GetDlgItem(hwnd,ui::INPUT.into()));
            let reminder=bounds(GetDlgItem(hwnd,2801));
            let remove=bounds(GetDlgItem(hwnd,2802));
            assert!(title.right<reminder.left && reminder.right<remove.left &&
                title.top>=reminder.top && title.bottom<=reminder.bottom);
            assert!(bounds(list).right-bounds(list).left < (title.right-title.left));
            let mut row=RECT::default();
            assert!(SendMessageW(list,LB_GETITEMRECT,0,&mut row as *mut _ as _)>=0);
            MapWindowPoints(list,hwnd,(&mut row as *mut RECT).cast(),2);
            // Render the same first line twice. If truncation hides the final
            // letter both captures are identical, irrespective of the font or DPI.
            row.bottom=row.top+((row.bottom-row.top) as f32*20.0/61.0).round() as i32;
            let first=render(hwnd,row);
            with_ui(|u|{u.records.get_mut("notes").unwrap()[0][1]="Coastal field guide B".into();core::note_rows(u);});
            let second=render(hwnd,row);
            assert!(first.pixels().zip(second.pixels()).filter(|(a,b)|a!=b).count()>=3,
                "same-prefix titles must show the distinguishing final letter at {zoom}%");
            if let Some(directory)=&output{
                save(directory,&format!("notes-title-{zoom}"),&render(hwnd,island::frame().body));
            }
        }
        // A native empty edit uses Windows' fixed gray placeholder on a dark
        // background unless Buddy paints the cue. Also check the idle More
        // icon, which must be discoverable before keyboard focus or hover.
        with_ui(|ui|{core::set(ui,"theme","dark");ui.apply_appearance();ui.layout();});
        SetFocus(GetDlgItem(hwnd,173));
        for id in [186,ui::MORE_GO as i32] {
            let control=GetDlgItem(hwnd,id);
            let mut bounds=RECT::default();GetClientRect(control,&mut bounds);
            if id==186 {
                let mut cue=[0u16;64];
                assert_ne!(SendMessageW(control,0x1502,cue.as_mut_ptr() as _,cue.len() as _),0);
                assert_eq!(GetWindowTextLengthW(control),0);
            }else{
                // Skip the border when checking for the ellipsis.
                bounds.left+=5;bounds.top+=5;bounds.right-=5;bounds.bottom-=5;
            }
            assert!(render(control,bounds).pixels().filter(|p|p[3]!=0 && p[0]>145&&p[1]>145&&p[2]>145).count()>=4,
                "expected a visible cue or idle icon on dark control {id}");
        }
        // Drive the monitor DPI inputs through the same layout and font update
        // paths without changing the virtual machine's physical display setup.
        for monitor_dpi in [96,144,192,96] {
            with_ui(|u|{
                u.zoom=100;u.monitor_dpi=monitor_dpi;
                let layout=island::Layout::new(RECT{left:0,top:0,right:2400,bottom:1400},
                    monitor_dpi,100,island::Placement::Center,376,&[]);
                let host=layout.host;
                island::configure(layout,true);island::request(true,true);
                SetWindowPos(hwnd,null_mut(),host.left,host.top,host.right-host.left,host.bottom-host.top,SWP_NOZORDER|SWP_NOACTIVATE);
                u.apply_appearance();u.layout();
            });
            let mut r=RECT::default();GetWindowRect(GetDlgItem(hwnd,173),&mut r);
            let scale=monitor_dpi as f32/96.0;
            assert_eq!(r.bottom-r.top,(31.0*scale).round() as i32,"real tab hit target after DPI change");
            let mut row=RECT::default();SendMessageW(GetDlgItem(hwnd,ui::LIST as i32),LB_GETITEMRECT,0,&mut row as *mut _ as _);
            assert_eq!(row.bottom-row.top,(61.0*scale).round() as i32,"accessible row scales after monitor change");
        }
        // Read what Windows actually exposes through MSAA, including subpages.
        let names=["Recent notifications","Widgets","Devices","Settings"];
        for (page,selected) in [("widgets",Some(1)),("audio",Some(2)),("studio",Some(2)),("settings",Some(3)),("diagnostics",Some(3)),("home",None)] {
            with_ui(|u|u.navigate(page));
            for (index,name) in names.iter().enumerate(){
                let expected=if selected==Some(index){format!("{name}, current page")}else{name.to_string()};
                assert_eq!(accessible_name(GetDlgItem(hwnd,180+index as i32)),expected,"on {page}");
            }
            if page=="widgets" {
                if let Some(directory)=&output{save(directory,"widgets-current-tool",&render(hwnd,island::frame().body));}
            }
        }
        for (page,active) in [("home",0),("files",1),("markup",2),("notes",3)]{
            with_ui(|u|u.navigate(page));
            for (index,name) in ["Home","Quick Access","Clipboard","Notes"].iter().enumerate(){
                let expected=if index==active{format!("{name}, current page")}else{name.to_string()};
                assert_eq!(accessible_name(GetDlgItem(hwnd,170+index as i32)),expected);
            }
        }
        let tab=GetDlgItem(hwnd,173);
        let previous=chrome::scroll::selection_colors();
        chrome::scroll::set_test_selection(Some((0x800000,0x00ffff)));
        let mut bounds=RECT::default();GetClientRect(tab,&mut bounds);
        let shot=render(tab,bounds);
        assert!(shot.pixels().filter(|p|p.0[..3]==[0,0,128]).count()>200,"active tab uses system selection background");
        assert!(shot.pixels().filter(|p|p.0[..3]==[255,255,0]).count()>3,"accessible selected ink");
        chrome::scroll::set_test_selection(previous);
        let mut tips=null_mut();
        loop {
            tips=FindWindowExW(null_mut(),tips,TOOLTIPS_CLASSW,null());
            assert!(!tips.is_null(),"the island owns a tooltip window");
            if GetWindow(tips,GW_OWNER)==hwnd{break;}
        }
        for (id,name) in [(180,names[0]),(181,names[1]),(182,names[2]),(183,names[3]),(184,"Collapse island")] {
            let mut buf=[0u16;256];
            let mut tool=TTTOOLINFOW{cbSize:std::mem::size_of::<TTTOOLINFOW>() as _,uFlags:TTF_IDISHWND,
                hwnd,uId:GetDlgItem(hwnd,id) as usize,lpszText:buf.as_mut_ptr(),..Default::default()};
            SendMessageW(tips,TTM_GETTEXTW,buf.len(),&mut tool as *mut _ as _);
            assert_eq!(String::from_utf16_lossy(&buf[..buf.iter().position(|c|*c==0).unwrap()]),name);
        }
        close_app(hwnd);
    });
    if supplied.is_none(){fs::remove_dir_all(fixtures).unwrap();}
}

#[test]
#[ignore="real RichEdit, clipboard and context menus on a private Windows desktop"]
fn home_note_images_keep_the_size_of_each_paste(){
    use windows_sys::Win32::UI::Controls::EM_SETSEL;
    use windows::Win32::UI::Controls::RichEdit::EM_GETSCROLLPOS;
    use sha2::{Digest,Sha256};
    use inline_images::ImageSize;

    // Drive the menu on this private desktop. EndMenu bounds a missing mnemonic.
    unsafe extern "system" fn choose_size(owner:HWND,_:u32,id:usize,_:u32){
        let popup=FindWindowW(wide("#32768").as_ptr(),null());
        if id==2{EndMenu();return}
        if !popup.is_null(){
            PostMessageW(popup,WM_CHAR,id,0);
            KillTimer(owner,id);
        }
    }
    unsafe fn dispatch_size_command(hwnd:HWND)->bool{
        let mut command=MSG::default();
        let mut resized=false;
        while PeekMessageW(&mut command,hwnd,WM_COMMAND,WM_COMMAND,PM_REMOVE)!=0{
            resized|=inline_images::control_action(command.wParam as u16)==Some("image-size");
            DispatchMessageW(&command);
        }
        resized
    }
    unsafe fn size_menu(hwnd:HWND,editor:HWND,cp:usize,dx:i32,key:u8){
        let mut point=POINT::default();
        SendMessageW(editor,0xd6,&mut point as *mut _ as _,cp as isize); // EM_POSFROMCHAR
        point.x+=dx;point.y+=16;ClientToScreen(editor,&mut point);
        SetTimer(editor,key as usize,30,Some(choose_size));SetTimer(editor,2,2500,Some(choose_size));
        SendMessageW(editor,WM_CONTEXTMENU,editor as _,(point.x as isize&65535)|(point.y as isize)<<16);
        KillTimer(editor,key as usize);KillTimer(editor,2);
        assert!(dispatch_size_command(hwnd),"image size menu command");
    }

    // Inspect the extent that RichEdit actually lays out, independently of
    // Buddy's saved width. The test station uses the normal 100% view.
    unsafe fn dimensions(editor:HWND)->(i32,i32){
        use windows::{core::Interface,Win32::UI::Controls::RichEdit::*};
        let mut ole=null_mut();
        SendMessageW(editor,EM_GETOLEINTERFACE,0,&mut ole as *mut _ as _);
        let rich=IRichEditOle::from_raw(ole);
        let mut object=REOBJECT{cbStruct:std::mem::size_of::<REOBJECT>() as u32,..Default::default()};
        rich.GetObject(0,&mut object,REO_GETOBJ_NO_INTERFACES).unwrap();
        let px=|n:i32|(f64::from(n)*96./2540.).round() as i32;
        (px(object.sizel.cx),px(object.sizel.cy))
    }
    unsafe fn drag_image(hwnd:HWND,editor:HWND,dx:i32,dy:i32,cancel:bool){
        let mut at=POINT::default();
        SendMessageW(editor,0xd6,&mut at as *mut _ as _,12);
        let (w,h)=dimensions(editor);
        let (mut num,mut den)=(0u32,0u32);
        SendMessageW(editor,windows::Win32::UI::Controls::RichEdit::EM_GETZOOM,&mut num as *mut _ as _,&mut den as *mut _ as _);
        let scale=if den==0{1.0}else{f64::from(num)/f64::from(den)};
        let px=|n:i32|(f64::from(n)*scale).round() as i32;
        let coord=|dx:i32,dy:i32|((at.x+px(w)-3+dx) as isize&65535)|((at.y+px(h)-3+dy) as isize)<<16;
        SendMessageW(editor,WM_LBUTTONDOWN,1,coord(0,0));
        assert_eq!(GetCapture(),editor,"corner starts a drag");
        SendMessageW(editor,WM_MOUSEMOVE,1,coord(dx,dy));
        if cancel{SendMessageW(editor,WM_KEYDOWN,27,0);}
        SendMessageW(editor,WM_LBUTTONUP,0,coord(dx,dy));
        assert_ne!(GetCapture(),editor);
        assert_eq!(dispatch_size_command(hwnd),!cancel,"only release should commit a drag");
    }

    let profile=env::temp_dir().join(format!("Buddy-home-images-{}-{}",std::process::id(),core::now()));
    let original=include_bytes!("../tests/fixtures/buddy-ocr.png");
    let id=format!("{:x}",Sha256::digest(original));
    storage::write_protected(&profile.join("images").join(format!("{id}.dpapi")),original).unwrap();
    let row=|fields:&[&str]|fields.iter().map(|v|v.to_string()).collect::<Vec<_>>();
    let body="Reference A\n\nReference B\n";
    let mut records=storage::Records::new();
    records.insert("settings".into(),vec![row(&["homeNote","ref"]),row(&["theme","light"])]);
    records.insert("notes".into(),vec![row(&["ref","Reference sheet",body,"0","1","","1"])]);
    records.insert("clipboard".into(),vec![row(&["image",&id,"1","0","800","240"])]);
    storage::save(&profile,&records).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_app(&profile,true,&[]);
        with_ui(|ui|{
            ui.navigate("clipboard");ui.select_row(0);
            workspace::action(ui,"clipboard","copy").unwrap();
            ui.navigate("notes");
        });
        let edit=GetDlgItem(hwnd,inline_images::NOTE_EDITOR as i32);
        for cp in [12,body.len()+1]{
            SendMessageW(edit,EM_SETSEL,cp,cp as _);SendMessageW(edit,WM_PASTE,0,0);
        }
        with_ui(|ui|ui.navigate("home"));
        let home=GetDlgItem(hwnd,inline_images::HOME_BODY as i32);
        assert_ne!(GetWindowLongW(home,GWL_STYLE) as u32&WS_VISIBLE,0);
        assert_ne!(GetWindowLongW(home,GWL_STYLE) as u32&ES_READONLY as u32,0);
        let check=|ui:&Ui,size:ImageSize|{
            let view=if ui.page=="home"{ui.home_note_view().unwrap()}else{&ui.images};
            let (text,pics)=view.contents().unwrap();
            assert_eq!(text,body);assert_eq!(pics.len(),2);
            assert_eq!(pics[0].id,pics[1].id);
            assert_eq!((pics[0].offset,pics[1].offset),(12,body.len()));
            assert_eq!(pics[0].size,size);
            assert_eq!(pics[1].size,inline_images::ImageSize::Preview);
        };
        read_ui(|u|check(u,ImageSize::Preview)).unwrap();
        with_ui(|ui|{
            let layout=island::Layout::new(RECT{left:0,top:0,right:1920,bottom:1080},96,100,island::Placement::Center,460,&[]);
            let host=layout.host;island::configure(layout,true);island::request(true,true);
            SetWindowPos(hwnd,null_mut(),host.left,host.top,host.right-host.left,host.bottom-host.top,SWP_NOZORDER|SWP_NOACTIVATE);
            island::apply_region(hwnd,&island::frame());ui.layout();
        });
        let capture=|hwnd,name|if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){
            save(&PathBuf::from(dir),name,&render(hwnd,island::frame().body));
        };
        capture(hwnd,"home-note-thumbnails");
        drag_image(hwnd,home,140,42,false);
        assert_eq!(dimensions(home),(352,106));
        capture(hwnd,"home-note-resized");
        size_menu(hwnd,home,12,16,b'f');
        read_ui(|u|{assert_eq!(u.page,"home");check(u,ImageSize::Full)}).unwrap();
        capture(hwnd,"home-note-full-size");
        // The original fixture has two lines of black lettering. Its full-sized
        // glyphs cover substantially more of the Home body than a thumbnail.
        let full=render(hwnd,island::frame().body);
        assert!(ink(&full,48,173,690,140)>1000,"the original reference paints inside Home");
        // Reach the right edge of an 800px reference inside the narrower card.
        let mut range=SCROLLINFO{cbSize:std::mem::size_of::<SCROLLINFO>() as _,fMask:SIF_PAGE|SIF_RANGE,..Default::default()};
        assert_ne!(GetScrollInfo(home,SB_HORZ,&mut range),0);
        assert!(range.nMax-range.nMin+1>range.nPage as i32);
        SendMessageW(home,WM_HSCROLL,SB_RIGHT as _,0);
        let mut scroll=POINT::default();
        SendMessageW(home,EM_GETSCROLLPOS,0,&mut scroll as *mut _ as _);
        assert!(scroll.x>0,"oversized references can be scrolled horizontally");
        close_app(hwnd);
        let reopened=create_app(&profile,true,&[]);
        read_ui(|u|check(u,ImageSize::Full)).unwrap();
        SendMessageW(GetDlgItem(reopened,ui::ACTION as i32),BM_CLICK,0,0);
        read_ui(|u|{assert_eq!(u.page,"notes");check(u,ImageSize::Full)}).unwrap();
        let edit=GetDlgItem(reopened,inline_images::NOTE_EDITOR as i32);
        // Click well beyond the old thumbnail's right edge.
        size_menu(reopened,edit,12,160,b'v');
        read_ui(|u|check(u,ImageSize::Preview)).unwrap();
        with_ui(|u|u.navigate("home"));
        read_ui(|u|check(u,ImageSize::Preview)).unwrap();
        let home=GetDlgItem(reopened,inline_images::HOME_BODY as i32);
        assert_eq!(dimensions(home),(212,64));
        drag_image(reopened,home,140,42,true);
        read_ui(|u|check(u,ImageSize::Preview)).unwrap();
        drag_image(reopened,home,140,42,false);
        assert_eq!(dimensions(home),(352,106));
        read_ui(|u|check(u,ImageSize::Width(352))).unwrap();
        close_app(reopened);

        let restored=create_app(&profile,true,&[]);
        read_ui(|u|check(u,ImageSize::Width(352))).unwrap();
        SendMessageW(GetDlgItem(restored,ui::ACTION as i32),BM_CLICK,0,0);
        let edit=GetDlgItem(restored,inline_images::NOTE_EDITOR as i32);
        assert_eq!(dimensions(edit),(352,106));
        with_ui(|u|{u.zoom=150;u.layout();});
        drag_image(restored,edit,-150,-45,false);
        with_ui(|u|{u.zoom=100;u.layout();});
        assert_eq!(dimensions(edit),(252,76));
        read_ui(|u|check(u,ImageSize::Width(252))).unwrap();
        with_ui(|u|{core::set(u,"scale","75");shell::position(u);u.navigate("home");});
        let home=GetDlgItem(restored,inline_images::HOME_BODY as i32);
        let (mut num,mut den)=(0u32,0u32);
        SendMessageW(home,windows::Win32::UI::Controls::RichEdit::EM_GETZOOM,&mut num as *mut _ as _,&mut den as *mut _ as _);
        assert!(den>0 && num*100==den*75,"Home RichEdit zoom {num}/{den} at 75%");
        drag_image(restored,home,-30,-9,false);
        read_ui(|u|check(u,ImageSize::Width(212))).unwrap();
        size_menu(restored,home,12,24,b'f');
        read_ui(|u|check(u,ImageSize::Full)).unwrap();
        with_ui(|u|{core::set(u,"scale","100");shell::position(u);u.navigate("notes");});
        let mut area=RECT::default();
        SendMessageW(edit,0xb2,0,&mut area as *mut _ as _);
        size_menu(restored,edit,12,32,b'w');
        let fitted=(area.right-area.left-1) as u32;
        assert_eq!(dimensions(edit).0,fitted as i32);
        read_ui(|u|check(u,ImageSize::Width(fitted))).unwrap();
        size_menu(restored,edit,12,32,b'v');
        with_ui(|u|u.navigate("home"));
        read_ui(|u|check(u,ImageSize::Preview)).unwrap();
        with_ui(|u|{core::set(u,"noteWidget","ref");u.save().unwrap();});
        close_app(restored);

        // The collapsed card receives the editor's posted command before the
        // island owner commits it. Exercise both steps through the actual menu.
        let pinned=create_app(&profile,false,&[island::Widget::Note]);
        let strip=FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null());
        let card=FindWindowExW(strip,null_mut(),wide("BuddyRustSideCard").as_ptr(),null());
        let editor=GetDlgItem(card,inline_images::NOTE_EDITOR as i32);
        assert!(!editor.is_null());
        for key in [b'f',b'w',b'v'] {
            // Full size can add a scrollbar and change the available fit width.
            let mut area=RECT::default();SendMessageW(editor,0xb2,0,&mut area as *mut _ as _);
            let expected=match key{b'f'=>ImageSize::Full,b'w'=>ImageSize::Width((area.right-area.left-1) as u32),_=>ImageSize::Preview};
            size_menu(card,editor,12,32,key);
            SendMessageW(pinned,side_widgets::MESSAGE,0,0);
            let saved=storage::load(&profile).unwrap();
            let images=inline_images::placements(&saved["notes"][0],saved.get(&inline_images::offset_key("ref")));
            assert_eq!(images[0].size,expected,"pinned note image size after menu key {}",key as char);
            assert_eq!(images[1].size,ImageSize::Preview,"only the selected paste should resize");
        }
        close_app(pinned);
    });
    fs::remove_dir_all(profile).unwrap();
}

pub(super) fn with_workflow_window(test:impl FnOnce(&Path,HWND)){
    workspace::with_private_test_desktop(||unsafe{
        let dir=env::temp_dir().join(format!("Buddy-workflows-{}-{}",std::process::id(),core::now()));
        storage::save(&dir,&storage::Records::new()).unwrap();
        let hwnd=create_app(&dir,true,&[]);
        test(&dir,hwnd);
        close_app(hwnd);
        fs::remove_dir_all(dir).unwrap();
    });
}

#[test]
#[ignore="uses an isolated window station and encrypted test profile"]
fn reminders_queue_across_restart_and_snooze(){
    workspace::with_private_test_desktop(||unsafe{
        let dir=env::temp_dir().join(format!("Buddy-reminder-{}-{}",std::process::id(),core::now()));
        let row=|id:&str,time:&str|vec![id.into(),format!("Reminder {id}"),"".into(),"0".into(),"1".into(),time.into(),"1".into()];
        let mut records=storage::Records::new();
        records.insert("notes".into(),vec![row("later","2"),row("first","1")]);
        storage::save(&dir,&records).unwrap();
        let hwnd=create_app(&dir,true,&[]);
        with_ui(|ui|{
            core::tick(ui);core::tick(ui);
            assert_eq!(ui.due_note.as_deref(),Some("first"));
        });
        close_app(hwnd);
        let hwnd=create_app(&dir,true,&[]);
        with_ui(|ui|{
            core::tick(ui);assert_eq!(ui.due_note.as_deref(),Some("first"));
            core::acknowledge_reminder(ui,true).unwrap();
            core::tick(ui);assert_eq!(ui.due_note.as_deref(),Some("later"));
            core::acknowledge_reminder(ui,false).unwrap();
            core::tick(ui);assert!(ui.due_note.is_none());
        });
        let disk=storage::load(&dir).unwrap();
        assert!(disk["notes"][0][5].is_empty());
        assert!(disk["notes"][1][5].parse::<u64>().unwrap()>core::now());
        close_app(hwnd);fs::remove_dir_all(dir).unwrap();
    });
}

#[test]
#[ignore="uses native editor and timer controls on a private desktop"]
fn rewrite_draft_and_skipped_focus_survive_navigation(){
    with_workflow_window(|_,hwnd|unsafe{
        with_ui(|ui|{
            core::set(ui,"pomSessions","3");
            ui.navigate("widgets");
        });
        let skip=GetDlgItem(GetDlgItem(hwnd,1900),1911);
        assert!(!skip.is_null());
        SendMessageW(skip,BM_CLICK,0,0);
        with_ui(|ui|{
            assert_eq!(core::setting(ui,"pomSessions","0"),"3");
            assert_eq!(core::setting(ui,"phase","Focus"),"Short break");
            core::timer_action(ui,"pom-skip").unwrap();
            core::set(ui,"pomEnd","1");core::tick(ui);
            assert_eq!(core::setting(ui,"pomSessions","0"),"4");
            assert_eq!(core::setting(ui,"phase","Focus"),"Long break");
            ui.navigate("rewrite");
        });
        let source=GetDlgItem(hwnd,3305);let result=GetDlgItem(hwnd,3306);let instruction=GetDlgItem(hwnd,3307);
        SetWindowTextW(source,wide("A manually typed draft").as_ptr());
        SetWindowTextW(instruction,wide("Keep all dates").as_ptr());
        with_ui(|ui|{
            ui.editor_rewrite_result("Earlier result");
            ui.navigate("home");ui.navigate("clipboard");ui.navigate("rewrite");
            assert_eq!(ui.detail(),"A manually typed draft");
            assert_eq!(ui.input(),"Keep all dates");
        });
        assert_eq!(ui::window_text(source,100),"A manually typed draft");
        assert_eq!(ui::window_text(result,100),"Earlier result");
    });
}

#[test]
#[ignore="in-process capture of the native chooser on a private Windows station"]
fn dark_widget_picker_keeps_native_rows_and_paints_the_selection(){
    let root=std::env::temp_dir().join(format!("Buddy-widget-picker-{}",std::process::id()));
    let profile=root.join("profile");
    std::fs::create_dir_all(&profile).unwrap();
    if let Some(fixtures)=std::env::var_os("BUDDY_ISLAND_FIXTURES"){
        std::fs::copy(PathBuf::from(fixtures).join("fixture-empty/state-v1.dpapi"),profile.join("state-v1.dpapi")).unwrap();
    }else{
        storage::save(&profile,&storage::Records::new()).unwrap();
    }
    let output=std::env::var_os("BUDDY_UI_CAPTURE_DIR").map(PathBuf::from);
    if let Some(folder)=&output{std::fs::create_dir_all(folder).unwrap();}
    workspace::with_private_test_desktop(||unsafe {
        use windows_sys::Win32::UI::Controls::{GetComboBoxInfo,COMBOBOXINFO};
        let root=create_app(&profile,true,&[]);
        with_ui(|ui|{core::set(ui,"theme","dark");ui.apply_appearance();
            ui.records.insert("notes".into(),(0..1000).map(|idx|vec![format!("id{idx}"),format!("Picker note {idx:04}"),"Text".to_owned(),"0".into(),"1".into(),"".into(),"1".into()]).collect());
            ui.navigate("widgets");});
        let control=GetDlgItem(GetDlgItem(root,1900),1903);assert!(!control.is_null());
        assert_eq!(SendMessageW(control,CB_GETCOUNT,0,0),1001);SetFocus(control);SendMessageW(control,CB_SETCURSEL,124,0);
        let mut combo=COMBOBOXINFO{cbSize:std::mem::size_of::<COMBOBOXINFO>() as _,..Default::default()};assert_ne!(GetComboBoxInfo(control,&mut combo),0);
        assert_ne!(GetWindowLongW(combo.hwndList,GWL_STYLE)&LBS_NODATA,0,"the comparison must exercise the virtualized collection");
        let accessible_label=|index:usize|{
            let len=SendMessageW(control,CB_GETLBTEXTLEN,index,0);assert!(len>0);
            let mut text=vec![0u16;len as usize+1];SendMessageW(control,CB_GETLBTEXT,index,text.as_mut_ptr() as _);
            String::from_utf16_lossy(&text[..len as usize])
        };
        assert_eq!(accessible_label(0),"Off");
        assert_eq!(accessible_label(124),"Picker note 0123");
        assert_eq!(accessible_label(1000),"Picker note 0999");
        assert_eq!(SendMessageW(control,CB_FINDSTRINGEXACT,usize::MAX,wide("PICKER NOTE 0123").as_ptr() as _),124);
        SendMessageW(control,CB_SHOWDROPDOWN,1,0);assert_ne!(SendMessageW(control,CB_GETDROPPEDSTATE,0,0),0);
        for (kind,h) in [("field",control),("list",combo.hwndList)]{
            let mut bounds=RECT::default();GetWindowRect(h,&mut bounds);let w=bounds.right-bounds.left;let hgt=bounds.bottom-bounds.top;
            assert!(w>0&&hgt>0&&w<1200&&hgt<1000);
            let area=RECT{left:0,top:0,right:w,bottom:hgt};
            let image=render_in_bounds(h,area,true,w,hgt);
            let painted=image.pixels().filter(|p|p[3]!=0).count();
            let dark=image.pixels().filter(|p|p[3]!=0 && p[0]<128 && p[1]<128 && p[2]<128).count();
            assert!(painted>(w*hgt/2) as usize,"{kind} painted {painted} pixels");
            assert!(dark>painted/2,"{kind} lost its dark surface");
            if let Some(folder)=&output{save(folder,&format!("widget-picker-{kind}"),&image);}
        }
        SendMessageW(control,CB_SHOWDROPDOWN,0,0);close_app(root);
    });
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore="exercises native diagnostics controls on a private Windows station"]
fn diagnostic_capture_survives_navigation_and_displays_the_saved_report(){
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    with_workflow_window(|dir,hwnd|unsafe{
        with_ui(|ui|ui.navigate("diagnostics"));
        let pane=GetDlgItem(hwnd,3700);
        let capture=GetDlgItem(pane,3701);
        assert!(!capture.is_null());
        assert_eq!(IsWindowEnabled(GetDlgItem(pane,3704)),0);
        SendMessageW(capture,BM_CLICK,0,0);
        assert_eq!(IsWindowEnabled(capture),0);
        with_ui(|ui|{
            ui.navigate("home");
            for _ in 0..15{activity::tick(ui);}
            ui.navigate("diagnostics");
        });
        let report=activity::diagnostics::latest(&dir.join("diagnostics")).unwrap().unwrap();
        let preview=ui::window_text(GetDlgItem(pane,3713),1024);
        assert!(preview.contains(&report.name) && preview.contains("15 samples") && preview.contains(&report.summary));
        assert_ne!(IsWindowEnabled(capture),0);
    });
}

#[test]
#[ignore="exercises the island, Notes controls and widget resizing on a private Windows desktop"]
fn compact_clock_timers_note_widget_and_pointer_leave(){
    with_workflow_window(|folder,hwnd|unsafe{
        let shown=|h:HWND|!h.is_null() && GetWindowLongW(h,GWL_STYLE) as u32 & WS_VISIBLE!=0;
        let width=||{let r=island::frame().body;r.right-r.left};
        let height=|h|{let mut r=RECT::default();GetClientRect(h,&mut r);r.bottom-r.top};
        let caption=||ui::window_text(GetDlgItem(hwnd,ui::COMPACT as i32),512);
        with_ui(|u|{
            core::set(u,"motion","on");shell::expand(u,false);shell::position(u);
        });
        let idle=width();
        assert_eq!(caption(),shell::clock("time-date",""));
        assert!(idle<346 && GetDlgItem(hwnd,108).is_null());
        with_ui(|u|{core::set(u,"pomEnd",&(core::now()+600000).to_string());shell::model_tick(u);});
        let focus=width();assert!(focus>idle && caption().contains("Focus "));
        with_ui(|u|{core::set(u,"watchStart",&core::now().to_string());shell::model_tick(u);});
        let both=width();assert!(both>focus && caption().contains("Focus ") && caption().contains("Stopwatch "));
        with_ui(|u|{core::set(u,"pomEnd","0");shell::model_tick(u);});
        assert!(width()<both && width()>idle && caption().contains("Stopwatch "));
        with_ui(|u|{core::set(u,"watchStart","0");shell::model_tick(u);});
        assert_eq!(width(),idle);
        println!("Native island widths: idle {idle}, focus {focus}, both {both}");
        with_ui(|u|{
            shell::expand(u,true);u.navigate("notes");u.run_action("new");
            core::set(u,"widgets","off");
        });
        let input=GetDlgItem(hwnd,ui::INPUT as i32);
        SetWindowTextW(input,wide("Widget check").as_ptr());
        let toggle=GetDlgItem(hwnd,2807);assert!(shown(toggle),"visible Notes widget toggle, state {:?}",read_ui(|u|(u.expanded,u.page,u.active_note.clone())));
        SendMessageW(toggle,BM_CLICK,0,0);
        assert_eq!(ui::window_text(toggle,80),"Hide widget");
        let id=read_ui(|u|core::setting(u,"noteWidget","").to_owned()).unwrap();
        assert!(!id.is_empty());
        with_ui(|u|{
            assert_eq!(core::setting(u,"widgets","off"),"on");
            assert_eq!(u.records["notes"][0][1],"Widget check");
            SetFocus(input);
            shell::pointer_at(u,true,true);
            shell::pointer_at(u,false,false);
        });
        std::thread::sleep(std::time::Duration::from_millis(350));
        with_ui(|u|{shell::pointer_at(u,false,false);assert!(!u.expanded,"leaving a focused title field should collapse the island");});
        let strip=FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null());
        let card=FindWindowExW(strip,null_mut(),wide("BuddyRustSideCard").as_ptr(),wide("Note side widget").as_ptr());
        assert!(shown(strip) && shown(card));
        for id in [402,403,404,405]{assert!(GetDlgItem(card,id).is_null());}
        let body=GetDlgItem(card,inline_images::NOTE_EDITOR as i32);
        let old=height(card);let old_editor=height(body);
        let xy=|y:i32|((y as u16 as usize)<<16|190)as isize;
        SendMessageW(card,WM_LBUTTONDOWN,1,xy(old-4));
        SendMessageW(card,WM_MOUSEMOVE,1,xy(old-84));
        assert_eq!(height(card),old-80);
        assert_eq!(height(body),old_editor-80);
        SendMessageW(card,WM_LBUTTONUP,0,xy(old-84));
        let grip=GetDlgItem(card,ui::RESIZE_HANDLE as i32);
        SendMessageW(grip,WM_KEYDOWN,0x26,0);
        let mut resize=MSG::default();assert_ne!(PeekMessageW(&mut resize,card,WM_COMMAND,WM_COMMAND,PM_REMOVE),0);
        DispatchMessageW(&resize);
        assert_eq!(height(card),old-100);
        let records=storage::load(folder).unwrap();
        assert!(records["settings"].iter().any(|r|r[0]=="noteWidgetHeight" && r[1].parse::<i32>().unwrap()<400));
        if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){
            let mut r=RECT::default();GetClientRect(card,&mut r);
            save(Path::new(&dir),"resized-note-widget",&render(card,r));
        }
        let title=GetDlgItem(card,411);
        SetWindowTextW(title,wide("Saved on close").as_ptr());
        SendMessageW(GetDlgItem(card,409),BM_CLICK,0,0);
        SendMessageW(hwnd,side_widgets::MESSAGE,0,0);
        assert!(!shown(strip));
        let records=storage::load(folder).unwrap();assert_eq!(records["notes"][0][1],"Saved on close");
        assert!(records["settings"].iter().any(|r|r[0]=="noteWidget" && r[1].is_empty()));
        with_ui(|u|{shell::expand(u,true);u.navigate("notes");});
        assert_eq!(ui::window_text(toggle,64),"Show as widget");
        SendMessageW(toggle,BM_CLICK,0,0);SendMessageW(toggle,BM_CLICK,0,0);
        assert_eq!(ui::window_text(toggle,64),"Show as widget");
        with_ui(|u|{
            let notes=u.records.get_mut("notes").unwrap();
            for i in 0..25{notes.push(vec![format!("n{i}"),format!("Note {i}"),"".into(),"0".into(),"1".into(),"".into(),"1".into()]);}
            core::note_rows(u);SendMessageW(u.list,LB_SETTOPINDEX,12,0);
            let active=u.active_note.clone();
            u.command(2803,18);
            assert_eq!(u.active_note,active,"pinning another row keeps the editor on the same note");
            assert_eq!(SendMessageW(u.list,LB_GETTOPINDEX,0,0),0,"the newly pinned note is visible at the top");
            assert_eq!(u.records["notes"].iter().find(|r|r[0]==u.note_ids[0]).unwrap()[3],"1");
        });
    });
}

#[test]
#[ignore="drags real widget windows on a private Windows desktop"]
fn each_widget_remembers_its_own_height(){
    use island::Widget::*;
    with_workflow_window(|folder,_|unsafe{
        with_ui(|u|{core::set(u,"motion","on");shell::expand(u,false);});
        let height=|card|{let mut r=RECT::default();GetClientRect(card,&mut r);r.bottom-r.top};
        let xy=|y:i32|((y as u16 as usize)<<16|100)as isize;
        let mut heights=Vec::new();
        for (widget,name,delta) in [(Camera,"Camera call controls",45),(Focus,"Pomodoro side widget",-90),(Stopwatch,"Stopwatch side widget",-120),(Clipboard,"Clipboard side widget",-60)]{
            with_ui(|u|{
                u.call_state=(widget==Camera).then(||"Camera live · 1".to_string());
                core::set(u,"pomWidget",if widget==Focus{"on"}else{"off"});
                core::set(u,"watchWidget",if widget==Stopwatch{"on"}else{"off"});
                if widget==Clipboard{
                    let row=["text","Resizing","1","0"].map(str::to_owned).to_vec();
                    u.records.insert("clipboard".into(),vec![row.clone()]);
                    u.records.insert("clipboard_widget".into(),vec![row]);
                }
                shell::position(u);
            });
            let strip=FindWindowW(wide("BuddyRustSideWidgets").as_ptr(),null());
            let card=FindWindowExW(strip,null_mut(),wide("BuddyRustSideCard").as_ptr(),wide(name).as_ptr());
            assert!(!card.is_null(),"{name}");
            let start=height(card);
            SendMessageW(card,WM_LBUTTONDOWN,1,xy(start-3));
            SendMessageW(card,WM_MOUSEMOVE,1,xy(start+delta-3));
            SendMessageW(card,WM_LBUTTONUP,0,xy(start+delta-3));
            assert_eq!(height(card),start+delta,"{name} drag");
            heights.push((widget,((height(card) as f32/island::scale_and_limit().0).round() as i32).to_string()));
        }
        let records=storage::load(folder).unwrap();
        for (widget,height) in heights {
            assert!(records["settings"].iter().any(|r|r[0]==widget.height_key() && r[1]==height),"{widget:?}");
        }
    });
}

#[test]
#[ignore="real Home wheel routing and Notes toolbar on a private Windows desktop"]
fn scroll_home_and_edit_note_lists() {
    use windows::Win32::UI::Controls::RichEdit::*;
    let fixtures=env::temp_dir().join(format!("Buddy-note-tools-{}-{}",std::process::id(),core::now()));
    seed_profiles(&fixtures);
    workspace::with_private_test_desktop(||unsafe {
        let h=create_app(&fixtures.join("fixture-image"),true,&[]);
        let body=(1..=75).map(|i|format!("Paragraph {i}")).collect::<Vec<_>>().join("\n");
        with_ui(|u|{
            let mut plain=u.records["notes"][0][..7].to_vec();
            plain[0]="plain".into();plain[2]=body.clone();
            u.records.get_mut("notes").unwrap().push(plain);
            u.select_home_note(Some("plain".into()));
        });
        let preview=GetDlgItem(h,inline_images::HOME_BODY as i32);
        ShowWindow(h,SW_SHOW);
        assert_ne!(GetWindowLongW(preview,GWL_STYLE) as u32&WS_VISIBLE,0,"Home preview {preview:p}, page and selection {:?}",read_ui(|u|(u.page,u.expanded,core::setting(u,"homeNote","").to_string())));
        let scroll=||SendMessageW(preview,windows_sys::Win32::UI::Controls::EM_GETFIRSTVISIBLELINE,0,0);
        let mut pt=POINT{x:15,y:15};ClientToScreen(preview,&mut pt);
        let mut wheel=MSG{hwnd:h,message:WM_MOUSEWHEEL,wParam:(-120i16 as u16 as usize)<<16,
            lParam:(pt.x as isize&65535)|((pt.y as isize)<<16),..Default::default()};
        chrome::scroll::route_wheel(&mut wheel);
        assert_eq!(wheel.hwnd,preview,"pointer over plain Home note routes wheel to its viewer");
        let mut bounds=RECT::default();GetWindowRect(preview,&mut bounds);
        let mut footer=RECT::default();GetWindowRect(GetDlgItem(h,ui::ACTION as i32),&mut footer);
        for (x,y) in [(bounds.left-4,pt.y),(footer.left+8,footer.top+4)] {
            wheel.hwnd=h;wheel.lParam=(x as isize&65535)|((y as isize)<<16);
            chrome::scroll::route_wheel(&mut wheel);
            assert_eq!(wheel.hwnd,preview,"Home note padding and footer route to the same document");
        }
        DispatchMessageW(&wheel);
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(2);
        while scroll()==0 && std::time::Instant::now()<deadline {
            let mut msg=MSG::default();
            while PeekMessageW(&mut msg,preview,0,0,PM_REMOVE)!=0 {TranslateMessage(&msg);DispatchMessageW(&msg);}
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let offset=scroll();assert!(offset>0);
        with_ui(|u|u.layout());assert_eq!(offset,scroll());
        with_ui(|u|{u.select_home_note(Some("example".into()));});
        assert_eq!(scroll(),0,"start at the top of a different note");
        with_ui(|u|{u.active_note=Some("example".into());u.navigate("notes");});
        let edit=GetDlgItem(h,inline_images::NOTE_EDITOR as i32);
        let click=|i:i32|{let button=GetDlgItem(h,2810+i);assert_ne!(GetWindowLongW(button,GWL_STYLE) as u32&WS_VISIBLE,0);SendMessageW(button,BM_CLICK,0,0);};
        let contents=||read_ui(|u|u.images.contents().unwrap()).unwrap();
        let (original,images)=contents();assert_eq!(images.len(),1);
        SendMessageW(edit,0xb1,0,-1);
        for (i,effect) in [CFE_BOLD,CFE_ITALIC,CFE_UNDERLINE,CFE_STRIKEOUT].into_iter().enumerate() {
            click(i as i32);
            let mut fmt=CHARFORMATW{cbSize:std::mem::size_of::<CHARFORMATW>() as _,..Default::default()};
            SendMessageW(edit,EM_GETCHARFORMAT,SCF_SELECTION as _,&mut fmt as *mut _ as _);
            assert_ne!(fmt.dwEffects.0 & effect.0,0);
        }
        click(4);
        let (bulleted,after)=contents();assert_eq!(bulleted,format!("• {original}"));
        assert_eq!(after[0].id,images[0].id);assert_eq!(after[0].offset,images[0].offset+2);
        with_ui(|u|core::save_note(u).unwrap());
        assert!(read_ui(|u|inline_images::saved_format(&u.records,"example").is_some()).unwrap());
        with_ui(|u|{u.active_note=Some("plain".into());u.navigate("notes");});
        SetWindowTextW(edit,wide("First\rSecond").as_ptr());
        SendMessageW(edit,0xb1,0,-1);click(5);
        assert_eq!(contents().0,"1. First\n2. Second");
        let enter=MSG{hwnd:edit,message:WM_KEYDOWN,wParam:13,..Default::default()};
        SendMessageW(edit,0xb1,8,8);
        assert!(inline_images::editor_shortcut(&enter));
        assert_eq!(contents().0,"1. First\n2. \n3. Second");
        SendMessageW(edit,WM_UNDO,0,0);assert_eq!(contents().0,"1. First\n2. Second");
        SendMessageW(edit,0xb1,0,-1);click(6);
        assert_eq!(contents().0,"☐ First\n☐ Second");
        let mut left=POINT::default();let mut right=POINT::default();
        SendMessageW(edit,0xd6,&mut left as *mut _ as _,0);
        SendMessageW(edit,0xd6,&mut right as *mut _ as _,1);
        let point=((left.x+right.x) as isize/2 & 65535)|(((left.y+3) as isize)<<16);
        SendMessageW(edit,WM_LBUTTONDOWN,1,point);SendMessageW(edit,WM_LBUTTONUP,0,point);
        assert_eq!(contents().0,"☑ First\n☐ Second");
        let mut keys=[0u8;256];assert_ne!(GetKeyboardState(keys.as_mut_ptr()),0);
        let mut ctrl=keys;ctrl[VK_CONTROL as usize]|=0x80;SetKeyboardState(ctrl.as_ptr());
        let toggled=inline_images::editor_shortcut(&enter);
        SetKeyboardState(keys.as_ptr());assert!(toggled);
        assert_eq!(contents().0,"☐ First\n☐ Second");
        SendMessageW(edit,WM_LBUTTONDOWN,1,point);SendMessageW(edit,WM_LBUTTONUP,0,point);
        let end=contents().0.encode_utf16().count();
        SendMessageW(edit,0xb1,end,end as _);
        assert!(inline_images::editor_shortcut(&MSG{hwnd:edit,message:WM_KEYDOWN,wParam:13,..Default::default()}));assert_eq!(contents().0,"☑ First\n☐ Second\n☐ ");
        assert!(inline_images::editor_shortcut(&MSG{hwnd:edit,message:WM_KEYDOWN,wParam:13,..Default::default()}));assert_eq!(contents().0,"☑ First\n☐ Second\n");
        with_ui(|u|{core::save_note(u).unwrap();u.navigate("home");u.select_home_note(Some("plain".into()));});
        assert_eq!(read_ui(|u|u.home_note_view().unwrap().body()).unwrap(),"☑ First\n☐ Second\n");
        close_app(h);
    });
    fs::remove_dir_all(fixtures).unwrap();
}

#[test]
#[ignore="repeated calendar resizing on a private Windows desktop"]
fn calendar_year_resizes_with_complete_margins() {
    with_workflow_window(|_,hwnd|unsafe{
        with_ui(|u|{
            core::set(u,"calendar","on");
            core::set(u,"calendarView","Week");
            u.reorder_navigation();
            core::set(u,"fiscalStart","2026-10-26");
            core::set(u,"fiscalEnd","2027-10-31");
            u.navigate("calendar");
        });
        for mode in [3987,3988,3987,3988] {
            SendMessageW(GetDlgItem(hwnd,mode),BM_CLICK,0,0);
            let before=island::frame().body;
            SendMessageW(GetDlgItem(hwnd,3989),BM_CLICK,0,0);
            let frame=island::frame();
            let r=frame.body;
            assert!(r.bottom>=before.bottom);
            let region=CreateRectRgn(0,0,0,0);
            assert_ne!(GetWindowRgn(hwnd,region),0);
            let mut bounds=RECT::default();
            GetRgnBox(region,&mut bounds);
            assert!(island::same_rect(bounds,r));
            let y=r.bottom-frame.radius-1;
            for x in [r.left+2,r.right-3] { assert_ne!(PtInRegion(region,x,y),0); }
            assert_eq!(PtInRegion(region,r.left,r.bottom-1),0);
            DeleteObject(region);
            let pixels=render(hwnd,r);
            for x in [2,pixels.width()-3] {
                assert_eq!(pixels.get_pixel(x,(y-r.top) as u32)[3],255);
            }
            assert_eq!(pixels.get_pixel(pixels.width()/2,pixels.height()-2)[3],255);
            assert_eq!(pixels.get_pixel(0,pixels.height()-1)[3],0);
            for id in 4000..4012 {
                let cell=GetDlgItem(hwnd,id);
                assert_ne!(GetWindowLongW(cell,GWL_STYLE) as u32 & WS_VISIBLE,0);
            }
        }
    });
}

#[test]
#[ignore="isolated Windows station with synthetic notes and appointments"]
fn search_resume_calendar_and_quick_settings(){
    let folder=env::temp_dir().join(format!("Buddy-session-test-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_window(&folder,true,&[]);
        let capture=|name:&str,h:HWND,r:RECT|{
            let pixels=render(h,r);
            if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){save(Path::new(&dir),name,&pixels);}
            pixels
        };
        let control=|id|GetDlgItem(hwnd,id);
        // A private, non-interactive window station can hide every ancestor.
        // Check the style Buddy sets on each control, as print_children does.
        let shown=|h|GetWindowLongW(h,GWL_STYLE)as u32&WS_VISIBLE;
        with_ui(|u|{
            core::set(u,"motion","on");
            let more=format!("A green frog\n{}The GREEN FROG", "Another line\n".repeat(45));
            core::set(u,"theme","light");u.apply_appearance();
            u.records.insert(inline_images::offset_key("example"),vec![vec!["18".into()]]);
            let notes=u.records.entry("notes".into()).or_default();
            notes.push(["example","Sketch","Before the image. After the image.","0","1","","1","placeholder"].map(str::to_owned).to_vec());
            notes.push(["one","Field notes",&more,"1","10","","10"].map(str::to_owned).to_vec());
            notes.push(["two","Green frog","A pond and a green frog","0","11","","11"].map(str::to_owned).to_vec());
            u.navigate("notes");
        });
        let search=control(186);
        SetFocus(search);
        SetWindowTextW(search,wide("green frog").as_ptr());
        let count=||read_ui(|u|u.match_count()).unwrap();
        let click=|id|{SendMessageW(control(id),BM_CLICK,0,0);};
        assert_eq!(count(),"1 / 4");
        let body=control(inline_images::NOTE_EDITOR as i32);
        let original=read_ui(|u|u.records.clone()).unwrap();
        let snapshot=capture("search",hwnd,island::frame().body);
        assert!(snapshot.pixels().any(|p|p[0]>230 && p[1]>140 && p[1]<205 && p[2]<100),"active hit should be painted");
        click(2809);assert_eq!(count(),"2 / 4");
        assert!(SendMessageW(body,0xce,0,0)>0,"scroll to the last line");
        click(2809);assert_eq!(count(),"3 / 4");
        assert_eq!(read_ui(|u|u.active_note.clone()).unwrap().as_deref(),Some("two"));
        click(2808);assert_eq!(count(),"2 / 4");
        with_ui(|u|{u.select_row(1);u.run_action("select");});
        assert_eq!(count(),"3 / 4");
        click(2809);click(2809);assert_eq!(count(),"1 / 4");
        click(2808);assert_eq!(count(),"4 / 4");
        with_ui(|u|{
            assert_eq!(u.records,original);
            assert!(!u.dirty_note);
            shell::expand(u,false);shell::expand(u,true);
            assert_eq!(u.page,"notes");assert_eq!(u.match_count(),"4 / 4");
            u.filter_notes("After the image".into()).unwrap();
            assert_eq!(u.match_count(),"1 / 1");
            u.filter_notes("nothing matches".into()).unwrap();
            assert_eq!(u.match_count(),"0 / 0");
            u.filter_notes(String::new()).unwrap();
            let mut png=std::io::Cursor::new(Vec::new());
            snapshot.write_to(&mut png,image::ImageFormat::Png).unwrap();
            workspace::view_png(u,png.get_ref()).unwrap();
        });
        let child=control(3950);
        let editor=read_ui(|u|u.markup.as_ref().unwrap().hwnd).unwrap();
        capture("editor",hwnd,island::frame().body);
        assert_eq!(child,editor,"the markup control ID resolves to the current editor");
        assert_eq!(GetParent(child),hwnd);
        assert_ne!(shown(child),0,"editor hidden");
        let tool=GetDlgItem(child,105);
        assert_ne!(shown(tool),0,"Text must be visible on first open");
        let mut bounds=RECT::default();GetWindowRect(child,&mut bounds);
        let mut copy=RECT::default();GetWindowRect(GetDlgItem(child,1),&mut copy);
        assert!(copy.right<=bounds.right && copy.left>bounds.left+(bounds.right-bounds.left)/2);
        SendMessageW(tool,BM_CLICK,0,0);
        let px=|n:i32|read_ui(|u|(n as f32*u.monitor_dpi as f32/96.*u.zoom as f32/100.).round()as i32).unwrap();
        let height=bounds.bottom-bounds.top-px(133);
        let width=(bounds.right-bounds.left-2*px(14)).min(height*snapshot.width()as i32/snapshot.height()as i32);
        let point=(px(14)+width-3)as isize|(((px(92)+height-4)as isize)<<16);
        SendMessageW(child,WM_LBUTTONDOWN,0,point);
        let draft=GetDlgItem(child,450);
        assert_ne!(shown(draft),0);
        SetWindowTextW(draft,wide("Draft label").as_ptr());
        let mut box_rect=RECT::default();GetWindowRect(draft,&mut box_rect);
        assert!(box_rect.left>=bounds.left && box_rect.right<=bounds.right && box_rect.bottom<=bounds.bottom-px(41));
        with_ui(|u|{shell::pointer_at(u,true,true);shell::pointer_at(u,false,false);});
        std::thread::sleep(std::time::Duration::from_millis(340));
        with_ui(|u|{
            shell::pointer_at(u,false,false);
            assert!(!u.expanded);
            assert_eq!(shown(child),0);
            shell::expand(u,true);
            assert_eq!(u.page,"markup");
            assert_eq!(control(3950),child);
            assert_ne!(shown(child),0);
            assert_eq!(ui::window_text(draft,64),"Draft label");
            SendMessageW(child,WM_COMMAND,441,0);
            core::set(u,"retention","45");
            shell::expand(u,false);
            u.collapsed_at=Some(std::time::Instant::now()-std::time::Duration::from_secs(20));
            shell::expand(u,true);assert_eq!(u.page,"markup");
            shell::expand(u,false);
            u.collapsed_at=Some(std::time::Instant::now()-std::time::Duration::from_secs(46));
            shell::expand(u,true);assert_eq!(u.page,"home");
            assert!(u.markup.is_none());
            core::set(u,"retention","0");u.navigate("notes");shell::expand(u,false);shell::expand(u,true);
            assert_eq!(u.page,"home");
            assert_eq!(shown(control(174)),0);
            core::set(u,"calendar","on");u.reorder_navigation();
            u.navigate("calendar");u.calendar_tick();
            u.sample_agenda();
        });
        assert_ne!(shown(control(174)),0);
        let events=control(101);
        let event_count=||SendMessageW(events,LB_GETCOUNT,0,0);
        assert_ne!(shown(events),0);
        assert_eq!(event_count(),2);
        assert_eq!(shown(control(3986)),0);
        assert_eq!(ui::window_text(control(4022),50),"December 22, 2026");
        capture("calendar-month",hwnd,island::frame().body);
        with_ui(|u|{u.navigate("notes");u.navigate("calendar");u.calendar_tick();});
        assert_eq!(event_count(),2,"returning to Calendar reuses the cached schedule");
        let select_event=|row|with_ui(|u|{u.select_row(row);u.command(ui::LIST,LBN_SELCHANGE as u16);});
        select_event(0);
        assert_eq!(shown(events),0);
        assert_ne!(shown(control(3985)),0);
        assert_ne!(shown(control(4022)),0,"the grid stays visible");
        assert!(ui::window_text(control(3986),1024).contains("meet.example.org"));
        capture("calendar-event",hwnd,island::frame().body);
        click(3984);assert_ne!(shown(events),0);
        select_event(1);
        assert_eq!(shown(control(3985)),0);
        assert!(ui::window_text(control(3986),1024).contains("Bring sketches."));
        click(4023);assert_ne!(shown(events),0);
        assert_eq!(event_count(),1);
        click(4024);assert_eq!(event_count(),1);
        click(4025);assert_eq!(event_count(),0);
        click(4022);
        with_ui(|u|{
            u.navigate("settings");
            core::set(u,"calendarView","Week");
            u.layout();
        });
        capture("calendar-settings",hwnd,island::frame().body);
        with_ui(|u|u.navigate("calendar"));
        assert_eq!(shown(control(4007)),0);
        assert_eq!(event_count(),8,"seven days plus the second event on Tuesday");
        capture("calendar-week",hwnd,island::frame().body);
        select_event(1);
        assert!(ui::window_text(control(3986),1024).contains("meet.example.org"));
        assert_ne!(shown(events),0);
        capture("calendar-week-event",hwnd,island::frame().body);
        click(3984);
        click(3980);assert_eq!(event_count(),7);
        click(3982);assert_eq!(event_count(),8);
        click(3989);
        with_ui(|u|{
            assert_eq!(core::setting(u,"calendarView",""),"Week");
            u.navigate("notes");u.navigate("calendar");
        });
        assert_eq!(event_count(),8,"returning uses the preferred week without reloading");
        click(3989);
        assert_eq!(ui::window_text(control(4011),50),"December 2026");
        capture("calendar-year",hwnd,island::frame().body);
        // Wednesday, Dec 23 in the fourth week of the miniature December.
        let december_day=|button,column|{
            let mut bounds=RECT::default();GetClientRect(button,&mut bounds);
            let x=bounds.right*(2*column+3)/16;
            let point=(x | ((bounds.bottom*2/3)<<16)) as isize;
            SendMessageW(button,WM_LBUTTONDOWN,1,point);
            SendMessageW(button,WM_LBUTTONUP,0,point);
        };
        december_day(control(4011),2);
        assert_eq!(event_count(),1);
        click(4022);click(3989);
        with_ui(|u|{
            u.navigate("settings");
            core::set(u,"calendarView","Year");
            core::set(u,"fiscalStart","2026-10-26");core::set(u,"fiscalEnd","2027-10-31");
            u.navigate("calendar");
        });
        assert_eq!(ui::window_text(control(4000),50),"November 2026");
        assert_eq!(ui::window_text(control(4011),50),"October 2027");
        click(3990);
        assert_eq!(ui::window_text(control(4000),50),"January 2026");
        click(3990);
        assert_eq!(ui::window_text(control(4001),50),"December 2026");
        capture("calendar-fiscal",hwnd,island::frame().body);
        // Select Tuesday, Dec 22 in the fiscal grid.
        december_day(control(4001),1);
        assert_eq!(event_count(),2);
        capture("calendar-fiscal-month",hwnd,island::frame().body);
        click(3987);
        assert_eq!(event_count(),8);
        capture("calendar-fiscal-week",hwnd,island::frame().body);
        click(3988);
        assert_ne!(shown(control(4022)),0);
        click(3982);
        assert_eq!(ui::window_text(control(4004),50),"January 1, 2027");
        assert_eq!(event_count(),0);
        with_ui(|u|{
            u.navigate("settings");core::set(u,"calendar","off");u.reorder_navigation();
            assert_eq!(shown(control(174)),0);
            assert!(ui::window_text(control(3986),1024).is_empty());
            core::set(u,"retention","15");core::set(u,"hide","45");
            shell::context_menu(u,hwnd,60|(60<<16));
        });
        let grid=FindWindowW(windows_sys::w!("BuddyIslandQuickSettings"),null());
        assert!(!grid.is_null());
        let mut area=RECT::default();GetClientRect(grid,&mut area);
        let mut tile=RECT::default();GetClientRect(GetDlgItem(grid,2),&mut tile);
        assert_eq!(tile.right,tile.bottom);
        assert!(ui::window_text(GetDlgItem(grid,10),100).contains("Hide duration"));
        capture("quick-settings",grid,area);
        SendMessageW(grid,WM_CLOSE,0,0);
        let content=control(3211);
        let has_setting=|name:&str|!FindWindowExW(content,null_mut(),null(),wide(name).as_ptr()).is_null();
        assert!(has_setting("Classic Outlook calendar") && has_setting("Capture 15 seconds"));
        assert!(has_setting("Default calendar view"));
        assert!(has_setting("Fiscal year start") && has_setting("Fiscal year end"));
        SendMessageW(GetDlgItem(control(3210),3202),BM_CLICK,0,0);
        assert!(has_setting("Minimized width") && has_setting("Minimized height"));
        capture("size-settings",hwnd,island::frame().body);
        with_ui(|u|{
            core::set(u,"compactWidth","260");core::set(u,"compactHeight","58");
            shell::position(u);shell::expand(u,false);
        });
        let r=island::frame().body;
        assert_eq!((r.right-r.left,r.bottom-r.top),(px(260),px(58)));
        capture("minimized",hwnd,r);
        close_app(hwnd);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="two native calendar pickers on a private Windows desktop"]
fn fiscal_pickers_change_only_the_chosen_boundary(){
    use windows_sys::Win32::UI::Controls::{DTM_SETSYSTEMTIME,GDT_VALID,GDT_NONE};
    unsafe extern "system" fn choose(owner:HWND,_:u32,id:usize,_:u32){
        let popup=FindWindowW(windows_sys::w!("BuddyWorkRustDialog"),null());
        if popup.is_null(){return}
        KillTimer(owner,id);
        let date=SYSTEMTIME{wYear:(id/10000)as u16,wMonth:(id/100%100)as u16,wDay:(id%100)as u16,..Default::default()};
        let picker=GetDlgItem(popup,10);
        if id==99{SendMessageW(picker,DTM_SETSYSTEMTIME,GDT_NONE as _,0);}
        else{SendMessageW(picker,DTM_SETSYSTEMTIME,GDT_VALID as _,&date as *const _ as _);}
        PostMessageW(popup,WM_COMMAND,IDOK as _,0);
    }
    let folder=env::temp_dir().join(format!("Buddy-fiscal-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_window(&folder,true,&[]);
        with_ui(|u|u.navigate("settings"));
        let pane=GetDlgItem(hwnd,3211);
        let pick=|control,date,start:&str,end:&str|{
            let button=GetDlgItem(pane,control);
            assert!(!button.is_null());
            assert_ne!(SetTimer(hwnd,date,50,Some(choose)),0);
            SendMessageW(button,BM_CLICK,0,0);
            KillTimer(hwnd,date);
            with_ui(|u|{
                assert_eq!(core::setting(u,"fiscalStart",""),start);
                assert_eq!(core::setting(u,"fiscalEnd",""),end);
            });
        };
        pick(3245,20261026,"2026-10-26","");
        pick(3246,20271031,"2026-10-26","2027-10-31");
        pick(3245,20261102,"2026-11-02","2027-10-31");
        pick(3246,99,"2026-11-02","");
        close_app(hwnd);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="native Quick Access controls on a private Windows desktop"]
fn quick_access_shelf(){
    let folder=env::temp_dir().join(format!("Buddy-shelf-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_window(&folder,true,&[]);
        with_ui(|u|{
            core::set(u,"theme","dark");u.apply_appearance();
            u.records.insert("quick".into(),[
                ["https://example.org/guide","Team handbook","web"],
                [r"C:\Windows\System32\notepad.exe","Notepad","app"],
                ["https://example.org/travel","Travel planner","web"],
                ["https://example.org/reports","Reports","web"],
            ].map(|r|r.map(str::to_owned).to_vec()).to_vec());
            u.records.insert("files".into(),vec![vec![folder.to_string_lossy().into_owned(),"Project files".into(),"link".into(),"0".into()]]);
            u.navigate("quick");
        });
        let view=GetDlgItem(hwnd,2200);
        let control=|id|GetDlgItem(view,id);
        let visible=|h|GetWindowLongW(h,GWL_STYLE)as u32&WS_VISIBLE!=0;
        let click=|id|{let h=control(id);assert!(visible(h),"control {id}");SendMessageW(h,BM_CLICK,0,0);};
        let capture=|name|{
            if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){save(Path::new(&dir),name,&render(hwnd,island::frame().body));}
        };
        let grid=control(2201);
        let card=|i|GetDlgItem(grid,2240+i*5);
        assert!(visible(card(0)));
        capture("quick-shelf");
        click(2217);
        assert!(!visible(grid));
        let fill=|id,value:&str|{SetWindowTextW(control(id),wide(value).as_ptr());};
        fill(2216,"example.org/guide");
        click(2218);
        assert!(visible(control(2216)));
        assert_eq!(read_ui(|u|u.records["quick"].len()),Some(4));
        fill(2216,"docs.example.org/planning");
        fill(2215,"Project wiki");
        capture("quick-link");
        click(2222);
        assert!(visible(grid));
        click(2210);
        with_ui(|u|assert!(u.fill_dropped_app(&[PathBuf::from(r"C:\Windows\System32\notepad.exe")])));
        assert_eq!(ui::window_text(control(2216),200),r"C:\Windows\System32\notepad.exe");
        capture("quick-app");
        with_ui(|u|assert!(u.quick_escape()));
        assert!(visible(grid));
        // Simulate a profile write error. Neither collection should change.
        with_ui(|u|u.read_error=Some("Profile is read-only.".into()));
        let original=read_ui(|u|u.records.clone()).unwrap();
        click(2217);
        fill(2216,"docs.example.org/planning");
        click(2218);
        assert!(visible(control(2216)));
        assert_eq!(read_ui(|u|u.records.clone()).unwrap(),original);
        click(2222);
        let move_right=||{SendMessageW(hwnd,WM_COMMAND,(0x7702<<16)|2240,card(0)as _);};
        let coords=|x:i32,y:i32|((y<<16)|x) as isize;
        let mut dest=POINT{x:35,y:35};
        MapWindowPoints(card(1),grid,&mut dest,1);
        SendMessageW(card(0),WM_LBUTTONDOWN,1,coords(20,30));
        SendMessageW(card(0),WM_MOUSEMOVE,1,coords(70,30));
        assert_eq!(windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture(),grid);
        SendMessageW(grid,WM_MOUSEMOVE,1,coords(dest.x,dest.y));
        SendMessageW(grid,WM_LBUTTONUP,0,coords(dest.x,dest.y));
        assert_ne!(windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture(),grid);
        assert_eq!(read_ui(|u|u.records.clone()).unwrap(),original);
        move_right();
        assert_eq!(read_ui(|u|u.records.clone()).unwrap(),original);
        with_ui(|u|{
            u.read_error=None;
            if let Err(e)=u.save(){
                assert!(e.contains("0x80070005"),"{e}");
                println!("Encrypted profile unavailable during UI test: {e}");
            }
        });
        if folder.join("state-v1.dpapi").exists(){
            move_right();
            assert_eq!(read_ui(|u|u.records["quick"][0][4].clone()).as_deref(),Some("0"));
            click(2217);
            fill(2216,"docs.example.org/planning");
            click(2218);
            assert!(visible(grid));
            let saved=storage::load(&folder).unwrap();
            assert_eq!(saved["quick"][4][1],"docs.example.org");
            assert_eq!(saved["quick"][0][4],"0");
        }
        close_app(hwnd);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="Home note wheel input on an isolated Windows desktop"]
fn home_hover_scroll(){
    use windows::Win32::UI::Controls::RichEdit::EM_GETSCROLLPOS;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    let folder=env::temp_dir().join(format!("Buddy-home-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let mut data=storage::Records::new();
        data.insert("settings".into(),[
            ["homeNote","demo"],["theme","dark"],["calendar","on"],
            ["homeLayout","left|agenda,quick,pinned,reminders,timers,clock"]
        ].map(|r|r.map(str::to_owned).to_vec()).to_vec());
        data.insert("quick".into(),[["https://example.org","Project wiki","web"],["planner.exe","Planner","app"]].map(|r|r.map(str::to_owned).to_vec()).to_vec());
        data.insert("clipboard".into(),[["text","Hidden entry","1","0"],["text","Meeting room 204","1","1"]].map(|r|r.map(str::to_owned).to_vec()).to_vec());
        let body=(1..=90).map(|n|format!("Project update {n}")).collect::<Vec<_>>().join("\n");
        let stamp=core::now().to_string();
        let reminder=(core::now()+60_000*25).to_string();
        data.insert("notes".into(),vec![["demo","Weekly review",&body,"0",&stamp,&reminder,&stamp].map(str::to_owned).to_vec()]);
        let h=create_window_with_records(&folder,true,&[],Some(data));
        with_ui(|u|{u.seed_home_picks();u.sample_home_agenda();});
        let dashboard=GetDlgItem(h,4103);
        let item=|id|GetDlgItem(dashboard,id);
        let capture=|name|{
            if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){save(Path::new(&dir),name,&render(h,island::frame().body));}
        };
        capture("home-overview");
        assert_eq!(GetWindowLongW(GetDlgItem(h,4100),GWL_STYLE)as u32&WS_VISIBLE,0);
        assert!(ui::window_text(item(4200),512).contains("Project review"));
        assert!(ui::window_text(item(4201),512).contains("Design workshop"));
        assert!(ui::window_text(item(4202),512).contains("Project wiki"));
        let pinned=ui::window_text(item(4203),512);
        assert!(pinned.contains("Meeting room 204")&&!pinned.contains("Hidden entry"),"{pinned}");
        with_ui(|u|{u.records.get_mut("clipboard").unwrap().reverse();u.records.get_mut("quick").unwrap().reverse();u.refresh_dashboard();});
        assert_eq!(ui::window_text(item(4203),512),pinned);
        assert!(ui::window_text(item(4202),512).contains("Project wiki"));
        SendMessageW(item(4203),BM_CLICK,0,0);
        assert_eq!(read_ui(|u|u.page),Some("home"));
        {
            use windows_sys::Win32::System::{DataExchange::*,Memory::*,Ole::CF_UNICODETEXT};
            assert_ne!(OpenClipboard(h),0);
            let data=GetClipboardData(CF_UNICODETEXT as u32);
            assert!(!data.is_null());
            let ptr=GlobalLock(data) as *const u16;
            let text=std::slice::from_raw_parts(ptr,GlobalSize(data)/2);
            let value=String::from_utf16_lossy(&text[..text.iter().position(|v|*v==0).unwrap()]);
            GlobalUnlock(data);CloseClipboard();
            assert_eq!(value,"Meeting room 204");
        }
        let editor=GetDlgItem(h,inline_images::HOME_BODY as _);
        assert!(!editor.is_null());
        let focus=GetFocus();
        assert_ne!(focus,editor);
        let pos=||{
            let mut p=POINT::default();
            SendMessageW(editor,EM_GETSCROLLPOS,0,&mut p as *mut _ as _);p.y
        };
        let at=|hwnd,x,y|{
            let mut p=POINT{x,y};ClientToScreen(hwnd,&mut p);
            (p.x as isize&65535)|((p.y as isize)<<16)
        };
        let pt=at(editor,25,25);
        let down=(-120i16 as u16 as usize)<<16;
        let mut msg=MSG{hwnd:h,message:WM_MOUSEWHEEL,wParam:down,lParam:pt,..Default::default()};
        chrome::scroll::route_wheel(&mut msg);
        assert_eq!(msg.hwnd,editor);
        if IsDialogMessageW(h,&msg)==0{DispatchMessageW(&msg);}
        let first=pos();
        SendMessageW(h,WM_MOUSEWHEEL,down,at(editor,-4,16));
        let second=pos();
        SendMessageW(editor,WM_MOUSEWHEEL,(-30i16 as u16 as usize)<<16,pt);
        let third=pos();
        println!("Unfocused note scroll positions: queued {first}, card padding {second}, partial wheel {third}");
        with_ui(|u|u.layout());
        let after=pos();
        let current=GetFocus();
        let wheel_msg=|delta:i16,x,y|{
            let mut m=MSG{hwnd:h,message:WM_MOUSEWHEEL,wParam:(delta as u16 as usize)<<16,lParam:at(dashboard,x,y),..Default::default()};
            chrome::scroll::route_wheel(&mut m);
            assert_eq!(m.hwnd,dashboard);
            DispatchMessageW(&m);
        };
        for _ in 0..12{wheel_msg(-120,32,16);}
        assert_eq!(pos(),third,"scrolling the cards must leave the note alone");
        capture("home-more");
        SendMessageW(editor,WM_MOUSEWHEEL,120<<16,pt);
        assert!(pos()<third);
        let click=|target|{SendMessageW(target,BM_CLICK,0,0);};
        let customize=||{
            with_ui(|u|u.navigate("settings"));
            let button=GetDlgItem(GetDlgItem(h,3211),3241);
            assert_eq!(ui::window_text(button,128),"Customize Home");
            click(button);
        };
        customize();
        click(GetDlgItem(h,4104));
        assert!(ui::window_text(item(4202),128).contains("Selected"));
        assert!(ui::window_text(item(4204),128).contains("Selected"));
        click(item(4201));
        assert!(ui::window_text(item(4201),128).contains("Selected"));
        capture("home-choices");
        click(GetDlgItem(h,4104));
        assert!(ui::window_text(item(4110),128).contains("calendar, on"));
        click(item(4112));
        assert!(ui::window_text(item(4110),128).contains("Quick Access, on"));
        click(item(4116));
        assert!(ui::window_text(item(4116),128).contains("clipboard, off"));
        capture("home-customize");
        click(GetDlgItem(h,4101));
        assert_eq!(read_ui(|u|u.page),Some("settings"));
        with_ui(|u|u.navigate("home"));
        assert!(ui::window_text(item(4110),128).contains("calendar"));
        assert_eq!(ui::window_text(item(4203),512),pinned);
        click(item(4201));
        assert_eq!(read_ui(|u|u.page),Some("calendar"));
        assert!(ui::window_text(GetDlgItem(h,3986),512).contains("Design workshop"));
        with_ui(|u|u.navigate("home"));
        with_ui(|u|{
            core::set(u,"theme","light");u.apply_appearance();
            core::set(u,"homeLayout","hidden|agenda,quick,pinned,reminders,timers,clock");
            u.layout();
        });
        assert_eq!(GetWindowLongW(editor,GWL_STYLE)as u32 & WS_VISIBLE,0);
        capture("home-grid");
        let config=read_ui(|u|core::setting(u,"homeLayout","").to_owned()).unwrap();
        customize();
        click(item(4110));
        with_ui(|u|u.read_error=Some("Read-only test profile".into()));
        click(GetDlgItem(h,4100));
        assert_eq!(read_ui(|u|core::setting(u,"homeLayout","").to_owned()),Some(config));
        with_ui(|u|{u.read_error=None;});
        click(GetDlgItem(h,4101));
        with_ui(|u|{
            u.navigate("home");
            core::set(u,"homeLayout","right|reminders,clock,-pinned,-agenda,-quick,-timers");
            core::set(u,"theme","dark");u.apply_appearance();u.layout();
        });
        let mut note_bounds=RECT::default();let mut cards=RECT::default();
        GetWindowRect(editor,&mut note_bounds);GetWindowRect(dashboard,&mut cards);
        assert!(note_bounds.left>cards.right,"Notes moved to the right of the cards");
        let initial=pos();
        let mut footer=MSG{hwnd:dashboard,message:WM_MOUSEWHEEL,wParam:down,
            lParam:at(GetDlgItem(h,ui::ACTION as i32),5,5),..Default::default()};
        chrome::scroll::route_wheel(&mut footer);
        assert_eq!(footer.hwnd,editor);
        DispatchMessageW(&footer);
        assert!(pos()>initial);
        let offset=pos();
        let mut other=MSG{hwnd:editor,message:WM_MOUSEWHEEL,wParam:down,lParam:at(dashboard,15,15),..Default::default()};
        chrome::scroll::route_wheel(&mut other);
        assert_eq!(other.hwnd,dashboard,"a card pane that fits must still keep wheel input off the note");
        DispatchMessageW(&other);
        assert_eq!(offset,pos());
        close_app(h);
        assert!(first>0 && second>first && third>second);
        assert_eq!(after,third);
        assert_eq!(current,focus);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="Week viewport on a private Windows desktop"]
fn week_start(){
    let folder=env::temp_dir().join(format!("Buddy-week-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let h=create_window(&folder,true,&[]);
        with_ui(|u|{
            core::set(u,"calendar","on");u.reorder_navigation();
            core::set(u,"calendarView","Week");
            u.navigate("calendar");
            u.sample_agenda();
        });
        let list=GetDlgItem(h,ui::LIST as i32);
        let top=||SendMessageW(list,LB_GETTOPINDEX,0,0);
        let click=|id|{SendMessageW(GetDlgItem(h,id),BM_CLICK,0,0);};
        let shot=|name|{
            if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){save(Path::new(&dir),name,&render(h,island::frame().body));}
        };
        let initial=top();
        println!("First visible row {initial}, row count {}",SendMessageW(list,LB_GETCOUNT,0,0));
        shot("week-today");
        SendMessageW(list,WM_VSCROLL,SB_LINEUP as _,0);
        let earlier=top();
        with_ui(|u|{u.show_calendar(false);u.layout();});
        let refreshed=top();
        shot("week-earlier");
        click(3981);
        let today=top();
        click(3980);
        let monday=top();
        click(3982);
        let again=top();
        with_ui(|u|{u.navigate("home");u.navigate("calendar");});
        let reopened=top();
        with_ui(|u|u.sample_week(6,0));
        let sunday=top();
        let mut point=POINT{x:60,y:170};
        ClientToScreen(list,&mut point);
        let mut wheel=MSG{hwnd:h,message:WM_MOUSEWHEEL,wParam:120<<16,
            lParam:(point.x as isize&65535)|((point.y as isize)<<16),..Default::default()};
        chrome::scroll::route_wheel(&mut wheel);
        DispatchMessageW(&wheel);
        let scrolled=top();
        with_ui(|u|u.sample_week(0,0));
        let empty_monday=top();
        with_ui(|u|u.sample_week(2,20));
        let busy=top();
        SendMessageW(list,LB_SETTOPINDEX,8,0);
        with_ui(|u|{u.show_calendar(false);u.layout();});
        let kept=top();
        close_app(h);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((initial,earlier,refreshed,today,monday,again,reopened),(3,2,2,3,0,3,3));
        assert_eq!(sunday,7,"empty Sunday still starts at the top");
        assert_eq!(wheel.hwnd,list);
        assert!(scrolled<sunday,"scroll back even with only one row remaining");
        assert_eq!((empty_monday,busy,kept),(0,3,8));
    });
}

#[test]
#[ignore="exercises a full-screen popup on a private Windows desktop"]
fn blackout_passes_input_and_scopes_keep_awake_to_agent_mode(){
    use windows_sys::Win32::System::Power::{SetThreadExecutionState,ES_CONTINUOUS,ES_SYSTEM_REQUIRED};
    use shell::blackout::start_on_private_station as start;
    let folder=env::temp_dir().join(format!("Buddy-blackout-{}-{}",std::process::id(),core::now()));
    fs::create_dir_all(&folder).unwrap();
    workspace::with_private_test_desktop(||unsafe{
        let hwnd=create_window(&folder,true,&[]);
        with_ui(|u|shell::context_menu(u,hwnd,60|(60<<16)));
        let grid=FindWindowW(windows_sys::w!("BuddyIslandQuickSettings"),null());
        let button=GetDlgItem(grid,11);
        let caption=ui::window_text(button,100);
        assert!(caption.contains("Agent Mode") && caption.contains("Double-click") && caption.contains("Ctrl+Alt+B"));
        if let Some(dir)=env::var_os("BUDDY_UI_CAPTURE_DIR"){
            let mut area=RECT::default();GetClientRect(grid,&mut area);
            save(Path::new(&dir),"blackout-quick",&render(grid,area));
        }
        let cover=||FindWindowW(windows_sys::w!("BuddyBlackout"),null());
        // The station itself is invisible. Check the top-level windows' own styles.
        let shown=|w|GetWindowLongW(w,GWL_STYLE) as u32 & WS_VISIBLE!=0;
        let original=SetThreadExecutionState(ES_CONTINUOUS);
        assert_ne!(original,0);
        SendMessageW(button,BM_CLICK,0,0);
        assert_eq!(IsWindow(grid),0);
        if shell::blackout::active(){
            SendMessageW(cover(),WM_HOTKEY,2,0);
        }
        assert!(cover().is_null() && shown(hwnd));
        assert_eq!(SetThreadExecutionState(ES_CONTINUOUS),ES_CONTINUOUS);
        with_ui(start);
        let h=cover();
        assert!(!h.is_null() && shown(h) && !shown(hwnd));
        let required=WS_EX_TOPMOST|WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_NOACTIVATE;
        assert_eq!(GetWindowLongW(h,GWL_EXSTYLE) as u32 & required,required);
        assert_eq!(SendMessageW(h,WM_NCHITTEST,0,0),HTTRANSPARENT as isize);
        assert_eq!(SendMessageW(h,WM_MOUSEACTIVATE,0,0),MA_NOACTIVATE as isize);
        assert_ne!(SetThreadExecutionState(ES_SYSTEM_REQUIRED) & ES_SYSTEM_REQUIRED,0);
        let check_bounds=||{
            let mut r=RECT::default();GetWindowRect(h,&mut r);
            assert_eq!((r.left,r.top),(GetSystemMetrics(SM_XVIRTUALSCREEN),GetSystemMetrics(SM_YVIRTUALSCREEN)));
            assert_eq!((r.right-r.left,r.bottom-r.top),(GetSystemMetrics(SM_CXVIRTUALSCREEN),GetSystemMetrics(SM_CYVIRTUALSCREEN)));
        };
        check_bounds();
        MoveWindow(h,20,20,160,80,0);SendMessageW(h,WM_DISPLAYCHANGE,0,0);
        check_bounds();
        let mut area=RECT::default();GetClientRect(h,&mut area);
        assert!(render(h,area).pixels().all(|p|p.0[..3]==[0,0,0]));
        SendMessageW(h,WM_MOUSEMOVE,0,0);
        SendMessageW(h,WM_LBUTTONDOWN,1,0);
        SendMessageW(h,WM_LBUTTONUP,0,0);
        SendMessageW(hwnd,WM_TIMER,2,0);
        assert!(shell::blackout::active() && !shown(hwnd));
        SendMessageW(h,WM_LBUTTONDBLCLK,1,0);
        SendMessageW(h,WM_LBUTTONUP,0,0);
        SendMessageW(h,WM_KEYDOWN,VK_ESCAPE as _,0);
        SendMessageW(hwnd,WM_HOTKEY,1,0);
        assert!(shell::blackout::active() && !shown(hwnd));
        SendMessageW(h,WM_HOTKEY,2,0);
        assert!(cover().is_null() && shown(hwnd));
        assert_eq!(SetThreadExecutionState(ES_CONTINUOUS),ES_CONTINUOUS);
        with_ui(start);
        shell::blackout::test_double_click();
        assert!(cover().is_null() && shown(hwnd));
        assert_eq!(SetThreadExecutionState(ES_CONTINUOUS),ES_CONTINUOUS);
        with_ui(start);
        SendMessageW(hwnd,WM_WTSSESSION_CHANGE,WTS_SESSION_LOCK as _,0);
        assert!(!shell::blackout::active() && !shown(hwnd));
        SendMessageW(hwnd,WM_WTSSESSION_CHANGE,WTS_SESSION_UNLOCK as _,0);
        assert_eq!(SetThreadExecutionState(ES_CONTINUOUS),ES_CONTINUOUS);
        with_ui(|u|{u.paused=true;ShowWindow(hwnd,SW_HIDE);start(u);});
        SendMessageW(cover(),WM_CLOSE,0,0);
        assert!(!shell::blackout::active() && !shown(hwnd));
        with_ui(start);
        close_app(hwnd);
        assert!(cover().is_null());
        assert_eq!(SetThreadExecutionState(original|ES_CONTINUOUS),ES_CONTINUOUS);
    });
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore="run alone on an isolated desktop with a synthetic CLI search path"]
fn clipboard_draft_editor_and_rewrite_preference(){
    with_workflow_window(|dir,hwnd|unsafe{
        let previous=["PATH","APPDATA"].map(|key|(key,env::var_os(key)));
        env::set_var("PATH",dir);
        env::set_var("APPDATA",dir);
        let click=|h:HWND|{assert!(!h.is_null());SendMessageW(h,BM_CLICK,0,0);};
        let control=|id|GetDlgItem(hwnd,id);
        let visible=|h|GetWindowLongW(h,GWL_STYLE) as u32 & WS_VISIBLE != 0;
        let card=|id|GetDlgItem(GetDlgItem(control(2200),2201),id);
        let pref=||GetDlgItem(control(3211),3245);
        let website="https://example.org/path?Case=Yes";
        with_ui(|ui|{
            ui.records.insert("clipboard".into(),[
                ["text","First line\r\nSecond","10","1"],
                ["link",website,"9","0"],
            ].map(|row|row.map(str::to_owned).to_vec()).to_vec());
            core::set(ui,"clipboardEditor","AI Rewrite");
            ui.navigate("settings");
        });
        click(GetDlgItem(control(3210),3204));
        assert!(!visible(pref()),"no default picker without a CLI");
        with_ui(|ui|ui.navigate("clipboard"));
        click(card(2241));
        assert_eq!(read_ui(|u|u.page),Some("text-editor"));
        let draft=control(3314);
        assert_eq!(ui::window_text(draft,100),"First line\r\nSecond");
        for id in [3301,3302,3305,3306,3307,3308]{assert!(!visible(control(id)));}
        SetWindowTextW(draft,wide("Edited text").as_ptr());
        click(control(3304));
        SetWindowTextW(draft,wide("").as_ptr());
        SendMessageW(draft,WM_PASTE,0,0);
        assert_eq!(ui::window_text(draft,100),"Edited text");
        click(control(3315));
        let saved=storage::load(dir).unwrap();
        assert_eq!(saved["clipboard"][0][1],"Edited text");
        assert_eq!(saved["clipboard"][1][3],"1");
        click(control(3300));
        click(card(2252));
        assert_eq!(ui::window_text(draft,100),website);

        // Only discovery runs. No CLI invocation or sign-in is needed.
        fs::write(dir.join("codex.exe"),[]).unwrap();
        with_ui(|ui|ui.navigate("settings"));
        click(GetDlgItem(control(3210),3204));
        assert!(visible(pref()));
        assert_eq!(ui::window_text(pref(),64),"AI Rewrite");
        with_ui(|ui|{
            ui.navigate("clipboard");
            workspace::card_action(ui,"clipboard",Some(2),"editclip").unwrap();
            assert_eq!(ui.page,"rewrite");
            assert_eq!(ui::window_text(control(3305),100),website);
            ui.navigate("settings");
            ui.select_row(core::OPTIONS.iter().position(|o|o.0=="clipboardEditor").unwrap());
            ui.set_input("Text editor");
            core::action(ui,"settings","apply").unwrap();
            ui.records=storage::load(dir).unwrap();
            assert_eq!(core::setting(ui,"clipboardEditor",""),"Text editor");
            ui.navigate("clipboard");
            workspace::card_action(ui,"clipboard",Some(0),"editclip").unwrap();
            assert_eq!(ui.page,"text-editor");
            assert_eq!(ui::window_text(draft,100),"Edited text");
            assert_eq!(ui::window_text(control(3305),100),website);
            assert!(!activity::rewrite_busy());
        });
        for (key,value) in previous{
            if let Some(value)=value{env::set_var(key,value)}else{env::remove_var(key)}
        }
    });
}
