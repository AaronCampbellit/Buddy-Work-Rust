use super::{effects,helper,read_image,choose_image,confirm};
use crate::{storage, Ui};
use serde_json::{Value,json};
use std::{cell::RefCell,path::{Path,PathBuf},time::{Duration, Instant}};
use windows::Win32::Security::Cryptography::{CryptStringToBinaryW,CRYPT_STRING_BASE64};
type Action=(&'static str,&'static str);
pub fn actions()->Vec<Action>{vec![
    ("inventory","Choose input"),("start","Start output"),("stop","Stop output"),("effects","Edit effects"),
    ("modes","Choose input format"),("switch","Switch live input"),("set","Set selected option"),("apply","Apply effects"),("discard","Discard draft"),
    ("preview","Preview live draft"),("standby-preview","Preview standby"),("output-preview","Preview output"),("sample","Preview camera only"),("pick-key","Sample chroma key"),
    ("sources","Picture-in-picture cameras"),("screens","Picture-in-picture displays"),("asset","Add selected image"),("remove-asset","Remove selected image"),
    ("scenes","Saved scenes"),("save-scene","Save new scene"),("update-scene","Update scene"),("load-scene","Load scene"),("delete-scene","Delete scene"),
    ("freeze","Freeze output"),("resume","Resume output"),("standby","Show standby"),("status","Refresh status"),
    ("available","Keep available for calls"),("unavailable","Remove call availability"),("on","Enable camera for calls"),("off","Disable camera for calls"),
    ("output","Set output format"),("retry","Retry camera"),("install","Install camera component")
]}
#[derive(PartialEq)]enum View{Effects,Sources,Screens,Scenes}
struct InputSelection{device:String,name:String,mode:i32,format:String}
impl InputSelection{
    fn load(state:&Value)->Self{
        Self{device:state["device"].as_str().unwrap_or("").into(),name:state["deviceName"].as_str().unwrap_or("").into(),
            mode:state["mode"].as_i64().and_then(|n|i32::try_from(n).ok()).unwrap_or(-1),format:state["modeName"].as_str().unwrap_or("").into()}
    }
    fn write(&self,state:&mut Value){
        state["device"]=self.device.clone().into();state["deviceName"]=self.name.clone().into();
        state["mode"]=self.mode.into();state["modeName"]=self.format.clone().into();
    }
}
struct Studio{preview:Option<crate::chrome::Picture>,input:InputSelection,dir:PathBuf,state:Value,draft:Value,assets:Value,view:View,rows:Vec<(String,String)>,child:Option<helper::CameraSession>,status_reply:Option<std::sync::mpsc::Receiver<Result<Value,String>>>,snapshot:Value,retries:u8, retry_at:Option<Instant>}
thread_local!{static STUDIO:RefCell<Option<Studio>>=const{RefCell::new(None)};}
impl Studio {
    fn load(profile:&Path)->Result<Self,String>{
        let dir=profile.join("camera-studio");let store=dir.join("studio.dpapi");
        let state:Value=if store.try_exists().map_err(|e|e.to_string())?{serde_json::from_slice(&storage::read_protected(&store,8*1024*1024)?).map_err(|_|"Saved camera preferences are unreadable.")?}else{effects::blank()};
        if !state["scenes"].is_array()||!state["assets"].is_object(){return Err("Saved camera preferences are invalid.".into());}
        effects::config(&state["effects"],&state["assets"],&dir)?;
        Ok(Self{preview:None,input:InputSelection::load(&state),dir,draft:state["effects"].clone(),assets:state["assets"].clone(),state,view:View::Effects,rows:vec![],child:None,status_reply:None,retries:0,retry_at:None,snapshot:json!({"ok":true,"state":"stopped","consumers":0})})
    }
    fn persist(&mut self,state:Value)->Result<(),String>{
        storage::write_protected(&self.dir.join("studio.dpapi"),&serde_json::to_vec(&state).map_err(|e|e.to_string())?)?;
        self.state=state;self.cleanup_images();Ok(())
    }
    fn cleanup_images(&self){
        let mut refs=std::collections::HashSet::new();
        for a in std::iter::once(&self.assets).chain(std::iter::once(&self.state["assets"])).chain(self.state["scenes"].as_array().into_iter().flatten().map(|s|&s["assets"])){
            if let Some(m)=a.as_object(){for f in m.values().filter_map(Value::as_str){refs.insert(f);}}
        }
        if let Ok(iter)=std::fs::read_dir(&self.dir){for entry in iter.flatten(){if let Some(name)=entry.file_name().to_str(){if name.len()==68&&name.ends_with(".png")&&name.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit)&&!refs.contains(name){let _=std::fs::remove_file(entry.path());}}}}
    }
    fn alive(&mut self)->bool{let yes=self.child.as_mut().is_some_and(|c|c.alive());if !yes{self.child.take();}yes}
    fn close(&mut self,detach:bool){self.preview=None;self.status_reply=None;if let Some(h)=self.child.take(){h.close(detach);}self.snapshot=json!({"ok":true,"state":"stopped","consumers":0});}
    fn send(&mut self,line:&str)->Result<Value,String>{
        if !self.alive(){return Err("Start the camera first.".into());}
        self.status_reply=None;
        let result=self.child.as_ref().unwrap().send(line);
        let v=match result{Ok(r)=>r,Err(e)=>{self.close(self.state["available"]==true);return Err(e)}};
        let v=helper::accepted(v)?;if v["state"].is_string(){self.snapshot=v.clone();}Ok(v)
    }
    fn poll_activity(&mut self, request: bool) -> Option<&Value> {
        use std::sync::mpsc::TryRecvError;
        if !self.alive() { self.status_reply=None; return None; }
        if let Some(reply)=&self.status_reply {
            match reply.try_recv() {
                Ok(Ok(status)) if status["ok"]==true => self.snapshot=status,
                Err(TryRecvError::Empty) => return Some(&self.snapshot),
                _ => { self.status_reply=None; return None; }
            }
            self.status_reply=None;
        }
        if request { self.status_reply=self.child.as_ref()?.request("status").ok(); }
        Some(&self.snapshot)
    }
    fn launch(&mut self,s:&Value)->Result<(),String>{
        if self.alive(){return Err("Stop the active output before starting another.".into());}
        let device=valid_id(&s["device"])?;let mode=s["mode"].as_i64().filter(|n|(-1..=i32::MAX as i64).contains(n)).ok_or("Invalid input mode.")?;
        let available=s["available"]==true;
        let file=effects::temporary(&self.dir,&effects::config(&s["effects"],&s["assets"],&self.dir)?)?;
        let mut args=vec![if available{"--run-available"}else{"--run"}.to_owned(),device,mode.to_string()];
        if available{let values=output(&s["output"])?;for n in values{args.push(n.to_string())}}
        args.push(file.0.to_string_lossy().into());if available{args.push(if s["cameraEnabled"]==true{"1"}else{"0"}.into());}
        let mut c=helper::Producer::start(&helper::installed()?,&args)?;
        let snapshot=helper::accepted(c.read(15)?)?;
        if let Some(error)=capture_error(&snapshot){c.close(self.state["available"]==true);return Err(error)}
        self.snapshot=snapshot;self.status_reply=None;self.child=Some(helper::CameraSession::new(c));
        self.retries=0;self.retry_at=None;Ok(())
    }
    fn start_output(&mut self,ui:&Ui,keep_available:bool)->Result<String,String>{
        let persistent=self.state["available"]==true;
        if keep_available && persistent{return Err("Buddy Camera is already available for calls.".into())}
        let mut next=self.current();
        next["available"]=(persistent||keep_available).into();
        next["cameraEnabled"]=true.into();
        self.ensure_consent(ui,&next["effects"],"Start output")?;
        let live=self.alive();
        if live {
            if !persistent || self.state["cameraEnabled"]==true{return Err("Camera output is already enabled.".into())}
            let switched=next["device"]!=self.state["device"] || next["mode"]!=self.state["mode"];
            let old=self.state.clone();
            if switched{self.commit_output(next.clone(),true)?;}
            let result=self.send("camera-on").and_then(|_|self.persist(next));
            if let Err(error)=result{
                let _=self.send("camera-off");
                if switched{self.commit_output(old,true)?;}
                return Err(error)
            }
        }else{
            if !component_ready()? && !install_component(ui,"Install Buddy Camera and start virtual output? Windows will request administrator permission.")?{
                return Err("Camera setup was canceled. Choose Start virtual camera to try again.".into())
            }
            self.launch(&next).map_err(|error|format!("Buddy Camera could not start. {error}"))?;
            if let Err(error)=self.persist(next){
                self.close(persistent);
                if keep_available{let _=helper::query(&helper::installed()?,&["--remove-available"],15);}
                return Err(error)
            }
        }
        Ok(status(&self.snapshot))
    }
    fn recover_available(&mut self,force:bool)->Result<(),String>{
        if self.state["available"]!=true||self.alive(){return Ok(());}
        if !force && (self.retries>=3||self.retry_at.is_some_and(|t| t>Instant::now())){
            return Err(self.snapshot["message"].as_str().unwrap_or("Camera unavailable; choose Retry camera.").into());
        }
        if force {self.retries=0;}
        match self.launch(&self.state.clone()){
            Ok(())=>Ok(()),
            Err(e)=>{
                self.retries+=1;self.retry_at=Some(Instant::now()+Duration::from_secs(2*u64::from(self.retries)));
                self.snapshot=json!({"ok":false,"state":"error","consumers":0,"message":e});
                Err(e)
            }
        }
    }
    fn commit_output(&mut self,next:Value,switch:bool)->Result<(),String>{
        let live=self.alive();
        let command=|s:&Value|->Result<(effects::Temp,String),String>{let cfg=effects::config(&s["effects"],&s["assets"],&self.dir)?;
            let f=effects::temporary(&self.dir,&cfg)?;let target=helper::quote(&f.0.to_string_lossy())?;
            let cmd=if switch{format!("switch {} {} {target}",helper::quote(&valid_id(&s["device"])?)?,s["mode"].as_i64().unwrap_or(-1))}else{format!("effects {target}")};Ok((f,cmd))};
        let (_next,cmd)=command(&next)?;
        if !live{return self.persist(next)}
        let old=self.state.clone();let (_previous,rollback)=command(&old)?;
        self.send(&cmd)?;
        if let Err(e)=self.persist(next){
            if self.send(&rollback).is_err(){self.close(false);}return Err(e);
        }
        Ok(())
    }
    fn commit_effects(&mut self,next:Value,switch:bool)->Result<(),String>{
        self.commit_output(next,switch)?;
        self.draft=self.state["effects"].clone();self.assets=self.state["assets"].clone();self.cleanup_images();Ok(())
    }
    fn fields(&mut self,ui:&Ui){self.view=View::Effects;
        self.rows=self.draft.as_object().into_iter().flat_map(|m|m.iter()).map(|(k,v)|(k.clone(),format!("{}    {}",label(k),display(v)))).collect();
        for slot in ["background","standby","logo"]{self.rows.push((format!("asset:{slot}"),format!("{} image    {}",label(slot),if self.assets[slot].is_string(){"added"}else{"none"})));}
        self.show(ui)
    }
    fn show(&self,ui:&Ui){ui.set_rows(&self.rows.iter().map(|x|x.1.clone()).collect::<Vec<_>>());}
    fn selected(&self,ui:&Ui)->Result<String,String>{ui.selected().and_then(|i|self.rows.get(i)).map(|r|r.0.clone()).ok_or("Select an item first.".into())}
    fn current(&self)->Value{
        let mut state=self.state.clone();self.input.write(&mut state);state
    }
    fn choose_input(&mut self,list:&super::InputList,id:&str,name:&str)->Result<(),String>{
        match list{
            super::InputList::Cameras=>{
                let device=valid_id(&Value::String(id.to_owned()))?;
                if device!=self.input.device{self.input.mode=-1;self.input.format.clear();}
                self.input.device=device;self.input.name=name.into();
            }
            super::InputList::Formats(device)=>{
                if device!=&self.input.device{return Err("Camera input changed. Choose its format again.".into());}
                self.input.mode=id.parse::<i32>().ok().filter(|i|*i>=-1).ok_or("Invalid camera format.")?;
                self.input.format=name.into();
            }
        }
        Ok(())
    }
    fn ensure_consent(&self,ui:&Ui,e:&Value,action:&str)->Result<(),String>{
        if effects::shared(e)&&!confirm(ui,&format!("{action} and share display {} with Buddy Camera?",e["pipSource"].as_str().unwrap_or(""))){return Err("Display sharing canceled.".into());} Ok(())
    }
    fn act(&mut self,ui:&mut Ui,key:&str)->Result<String,String>{
        match key{
        "effects"=>{self.fields(ui);return Ok("Select a setting, enter its value, then use Set selected option.".into())}
        "sources"|"screens"=>{
            let exe=helper::installed()?;
            let (command,field,view)=if key=="screens"{("--screens","screens",View::Screens)}else{("--list","devices",View::Sources)};
            let response=helper::query(&exe,&[command],15)?;
            self.rows=response[field].as_array().into_iter().flatten().filter_map(|v|Some((valid_id(&v["id"]).ok()?,v["name"].as_str()?.into()))).collect();
            self.view=view;self.show(ui);return Ok(format!("{} options. Select a row to choose it.",self.rows.len()));
        }
        "scenes"=>{self.view=View::Scenes;self.rows=self.state["scenes"].as_array().unwrap().iter().enumerate().map(|(i,s)|(i.to_string(),format!("{}{}",s["name"].as_str().unwrap_or("Scene"),if effects::shared(&s["effects"]){" · shares display"}else{""}))).collect();self.show(ui);return Ok(format!("{} saved scenes.",self.rows.len()));}
        "select"=>{let row=self.selected(ui)?;match self.view{
            View::Effects=>{ui.set_input(&display(&self.draft[&row]));ui.set_detail(&if row.starts_with("asset:"){"Use Add selected image or Remove selected image.".into()}else{format!("{}\r\n{}",label(&row),hint(&row))});}
            View::Sources|View::Screens=>{self.draft["pipKind"]=if self.view==View::Sources{"camera"}else{"screen"}.into();self.draft["pipSource"]=row.into();self.draft["pipEnabled"]=true.into();ui.set_detail("Picture-in-picture source staged. Apply effects to activate it.");}
            View::Scenes=>{let scene=&self.state["scenes"][row.parse::<usize>().map_err(|_|"Invalid scene.")?];ui.set_input(scene["name"].as_str().unwrap_or(""));ui.set_detail(&format!("Input {} · mode {}",scene["device"].as_str().unwrap_or(""),scene["mode"]));}
        }return Ok(String::new());}
        "set"=>{let row=self.selected(ui)?;if self.view!=View::Effects||row.starts_with("asset:"){return Err("Choose an effect setting first.".into());}self.draft[&row]=effects::value(&row,ui.input().trim())?;self.fields(ui);if let Some(i)=self.rows.iter().position(|(key,_)|*key==row){ui.select_row(i);}return Ok("Draft updated.".into());}
        "asset"|"remove-asset"=>{let row=self.selected(ui)?;let slot=row.strip_prefix("asset:").ok_or("Select a background, standby or logo image row.")?;if key=="asset"{let Some(path)=choose_image(ui)? else{return Ok(String::new())};self.assets[slot]=effects::asset(&read_image(&path)?,&self.dir)?.into();}else{self.assets.as_object_mut().unwrap().remove(slot);if slot=="logo"{self.draft["logoEnabled"]=false.into();}if slot=="background"&&self.draft["backgroundMode"]!="blur"{self.draft["enabled"]=false.into();}}self.cleanup_images();self.fields(ui);return Ok("Draft image updated.".into());}
        "discard"=>{if self.alive(){self.send("preview-clear")?;}self.draft=self.state["effects"].clone();self.assets=self.state["assets"].clone();self.cleanup_images();self.fields(ui);return Ok("Draft discarded.".into());}
        "apply"=>{self.ensure_consent(ui,&self.draft,"Apply effects")?;let mut s=self.state.clone();s["effects"]=self.draft.clone();s["assets"]=self.assets.clone();self.commit_effects(s,false)?;return Ok("Effects applied.".into());}
        "save-scene"|"update-scene"|"delete-scene"|"load-scene"=>{
            let mut s=self.state.clone();let scenes=s["scenes"].as_array_mut().unwrap();
            let index=if key!="save-scene"{if self.view!=View::Scenes{return Err("Select a saved scene.".into());}let i=self.selected(ui)?.parse::<usize>().map_err(|_|"Invalid scene.")?;if i>=scenes.len(){return Err("Scene no longer exists.".into());}Some(i)}else{None};
            if key=="load-scene"{let scene=scenes[index.unwrap()].clone();self.ensure_consent(ui,&scene["effects"],"Load scene")?;for k in ["effects","assets","device","mode","deviceName","modeName"]{s[k]=scene[k].clone();}self.commit_effects(s,true)?;self.input=InputSelection::load(&self.state);self.fields(ui);return Ok("Scene loaded.".into());}
            if key=="delete-scene"{scenes.remove(index.unwrap());}else{let name=ui.input().trim().to_owned();if name.is_empty()||name.chars().count()>80||name.chars().any(char::is_control){return Err("Enter a scene name (1–80 characters).".into());}
                let dev=valid_id(&self.current()["device"])?;let scene=json!({"name":name,"effects":self.state["effects"],"assets":self.state["assets"],"device":dev,"mode":self.input.mode,"deviceName":self.input.name,"modeName":self.input.format});if let Some(i)=index{scenes[i]=scene}else{if scenes.len()>=256{return Err("Remove a scene before saving another.".into());}scenes.push(scene);}}
            self.persist(s)?;return self.act(ui,"scenes");
        }
        "status"=>{self.recover_available(false)?;let v=if self.alive(){self.send("status")?}else{helper::query(&helper::installed()?,&["--status"],15)?};return Ok(status(&v));}
        "pick-key"=>{
            let current=self.send("status")?;
            if !matches!(current["state"].as_str(),Some("live"|"frozen")) {
                return Err("Start live camera output before sampling its chroma key.".into());
            }
            let frame=preview_image(&self.send("preview-camera")?)?;
            super::key_picker::open(ui.hwnd.0,frame)?;
            return Ok("Click the background color in the paused camera snapshot.".into());
        }
        "preview"|"standby-preview"|"sample"|"output-preview"=>{
            self.preview=None;
            let r=match key{"sample"=>self.send("preview-camera")?,"output-preview"=>self.send("preview")?,_=>{
                let safe=effects::preview(&self.draft,&self.state["effects"]);let f=effects::temporary(&self.dir,&effects::config(&safe,&self.assets,&self.dir)?)?;
                let t=if key=="standby-preview"{"1"}else{"0"};let name=f.0.to_string_lossy();if self.alive(){self.send(&format!("preview-draft {} {t}",helper::quote(&name)?))?}else{helper::query(&helper::installed()?,&["--preview",&name,t],15)?}
            }};
            self.preview=Some(crate::chrome::Picture::new(preview_image(&r)?.into_rgba8()));
            return Ok("Camera preview updated.".into());
        }
        "freeze"|"resume"|"standby"=>return self.send(key).map(|v|status(&v)),
        "start"|"available"=>return self.start_output(ui,key=="available"),
        "unavailable"=>{if self.state["available"]!=true{return Ok("Call availability is already off.".into());}self.close(false);helper::query(&helper::installed()?,&["--remove-available"],15)?;let mut s=self.state.clone();s["available"]=false.into();self.persist(s)?;}
        "stop" if self.state["available"]!=true=>{self.close(false);}
        "off"|"on"|"stop"=>{if self.state["available"]!=true{return Err("Enable call availability first.".into());}let on=key=="on";let old=self.state.clone();let mut s=old.clone();s["cameraEnabled"]=on.into();
            if let Err(e)=self.persist(s.clone()){if !on{self.close(false);}return Err(e);}
            let res=if self.alive(){self.send(if on{"camera-on"}else{"camera-off"}).map(|_|())}else if on{self.ensure_consent(ui,&s["effects"],"Enable camera").and_then(|_|self.launch(&s))}else{Ok(())};
            if let Err(e)=res{if on{self.persist(old)?;}else{self.close(false);}return Err(e);}}
        "retry"=>{if self.state["available"]!=true{return Err("Enable call availability first.".into());}if self.alive(){self.send("resume")?;}else{self.recover_available(true)?;}}
        "switch"=>{if !self.alive(){return Err("Start the virtual camera first.".into());}let s=self.current();self.commit_output(s,true)?;}
        "output"=>{let parts:Vec<_>=ui.input().split(['x','×','@','/',' ']).filter(|x|!x.is_empty()).map(|n|n.parse::<u32>()).collect::<Result<_,_>>().map_err(|_|"Enter width x height @ fps, e.g. 1280x720@30.")?;let mut p=parts;if p.len()==3{p.push(1);}let v=json!(p);output(&v)?;if self.state["available"]==true{return Err("Remove call availability before choosing the output format.".into());}let mut s=self.state.clone();s["output"]=v;self.persist(s)?;return Ok("Output format saved.".into());}
        "install"=>{if self.alive(){return Err("Stop camera output before installing.".into());}return Ok(if install_component(ui,"Install or upgrade Buddy Camera for this computer? Windows will request administrator permission.")?{"Camera component installed."}else{"Installation canceled."}.into());}
        _=>return Err("Unknown camera action.".into()),
        }
        Ok(status(&self.snapshot))
    }
}
fn component_ready()->Result<bool,String>{
    let Ok(exe)=helper::installed() else{return Ok(false)};
    Ok(helper::query(&exe,&["--status"],15)?["installed"]==true)
}
fn install_component(ui:&Ui,prompt:&str)->Result<bool,String>{
    if !confirm(ui,prompt){return Ok(false)}
    helper::query(&helper::installer()?,&["--install"],120)?;
    if !component_ready()?{return Err("Buddy Camera registration did not complete. Run camera setup again.".into())}
    Ok(true)
}
fn capture_error(snapshot:&Value)->Option<String>{
    (snapshot["state"]=="error").then(||snapshot["message"].as_str().filter(|s|!s.is_empty())
        .unwrap_or("Windows could not read frames from the selected camera.").to_owned())
}
pub(crate) fn output_failure()->Option<String>{
    STUDIO.with(|slot|capture_error(&slot.try_borrow().ok()?.as_ref()?.snapshot))
}
fn status(v:&Value)->String{format!("Camera {} · {} calling applications{}",v["state"].as_str().unwrap_or("ready"),v["consumers"].as_u64().unwrap_or(0),v["message"].as_str().map(|s|format!(" · {s}")).unwrap_or_default())}
fn valid_id(v:&Value)->Result<String,String>{v.as_str().filter(|s|!s.is_empty()&&s.len()<=4096&&!s.chars().any(char::is_control)).map(str::to_owned).ok_or("Choose a connected input camera.".into())}
fn output(v:&Value)->Result<[u32;4],String>{let a=v.as_array().filter(|a|a.len()==4).ok_or("Choose a valid output resolution and frame rate.")?;let mut values=[0u32;4];for(i,v)in a.iter().enumerate(){values[i]=v.as_u64().and_then(|n|u32::try_from(n).ok()).filter(|v|*v>0).ok_or("Invalid output setting.")?;}let[w,h,n,d]=values;if w%2!=0||h%2!=0||u128::from(w)*u128::from(h)*3/2>u32::MAX.into()||10_000_000u64*u64::from(d)<u64::from(n){return Err("Unsupported output resolution or frame rate.".into());}Ok(values)}
fn label(k:&str)->String{let mut out=String::new();for (i,c)in k.chars().enumerate(){if i==0{out.extend(c.to_uppercase());}else if c.is_uppercase(){out.push(' ');out.extend(c.to_lowercase());}else{out.push(c);}}out}
fn display(v:&Value)->String{match v{Value::String(s)=>s.clone(),Value::Null=>String::new(),_=>v.to_string()}}
fn hint(k:&str)->&'static str{match k{"backgroundMode"=>"green-screen, blur or replace","backgroundFit"|"standbyFit"=>"cover or contain","pipKind"=>"camera or screen","pipLayout"=>"inset or presentation","nameCorner"|"logoCorner"|"pipCorner"=>"0 upper left, 1 upper right, 2 lower left, 3 lower right","pipMode"=>"-1 for automatic","pipSource"=>"Use Picture-in-picture cameras or displays to choose from connected inputs.","pipSize"=>"15–50 percent","logoSize"=>"5–40 percent",k if k.to_lowercase().contains("color")||k=="nameBackground"=>"Color in #RRGGBB format",k if k.ends_with("Enabled")||matches!(k,"enabled"|"mirrorCamera"|"mirrorOutput")=>"on or off",_=>"Enter the value in the field above and choose Set selected option."}}
fn preview_image(v:&Value)->Result<image::DynamicImage,String>{
    let data=v["preview"].as_str().and_then(|s|s.strip_prefix("data:image/bmp;base64,")).ok_or("No image available.")?;
    if data.is_empty()||data.len()>4*1024*1024{return Err("Invalid camera preview size.".into());}
    let chars:Vec<_>=data.encode_utf16().collect();let mut n=0;unsafe{
        CryptStringToBinaryW(&chars,CRYPT_STRING_BASE64,None,&mut n,None,None).map_err(|e|e.to_string())?;
        let mut b=vec![0u8;n as usize];CryptStringToBinaryW(&chars,CRYPT_STRING_BASE64,Some(b.as_mut_ptr()),&mut n,None,None).map_err(|e|e.to_string())?;b.truncate(n as usize);
        super::ocr::decode(&b,4_000_000)
    }
}
pub(crate) fn paint_studio_preview(dc:windows_sys::Win32::Graphics::Gdi::HDC,area:windows_sys::Win32::Foundation::RECT,background:u32){
    STUDIO.with(|cell|{
        let Ok(slot)=cell.try_borrow() else{return};
        if let Some(frame)=slot.as_ref().and_then(|studio|studio.preview.as_ref()){
            frame.draw(dc,area,false,background);
        }
    });
}
pub fn sampled_color(ui:&Ui,color:&str)->Result<String,String>{
    with(&ui.profile,|s|{
        s.draft["keyColor"]=effects::value("keyColor",color)?;
        s.fields(ui);
        if let Some(i)=s.rows.iter().position(|r|r.0=="keyColor"){ui.select_row(i);}
        ui.set_input(color);
        ui.set_detail("Sampled from the source camera frame. Choose Apply effects to use this key.");
        Ok(format!("Draft chroma key set to {color}."))
    })
}
fn with<T>(p:&Path,f:impl FnOnce(&mut Studio)->Result<T,String>)->Result<T,String>{STUDIO.with(|cell|{
    let mut b=cell.try_borrow_mut().map_err(|_|"Camera studio is busy.")?;if b.as_ref().is_none_or(|s|s.dir!=p.join("camera-studio")){if let Some(mut old)=b.take(){old.close(old.state["available"]==true);}*b=Some(Studio::load(p)?);} f(b.as_mut().unwrap())
})}
pub fn render(ui:&Ui)->String{with(&ui.profile,|s|{s.fields(ui);Ok(status(&s.snapshot))}).unwrap_or_else(|e|e)}
pub fn action(ui:&mut Ui,key:&str)->Result<String,String>{super::key_picker::cancel();let p=ui.profile.clone();with(&p,|s|s.act(ui,key))}
pub(crate) fn poll_activity(request:bool)->Option<String>{
    STUDIO.with(|slot|{
        let mut slot=slot.try_borrow_mut().ok()?;
        let status=slot.as_mut()?.poll_activity(request)?;
        let count=status["consumers"].as_u64()?;
        (count>0).then(||format!("Camera {} · {count}",status["state"].as_str().unwrap_or("active")))
    })
}
pub fn activity()->Result<Value,String>{STUDIO.with(|cell|{let mut b=cell.try_borrow_mut().map_err(|_|"Camera studio is busy.")?;match b.as_mut(){Some(s) if s.child.is_some()=>if s.alive(){s.send("status")}else{Ok(json!({"ok":true,"state":"stopped","consumers":0}))},_=>Ok(json!({"ok":true,"state":"stopped","consumers":0}))}})}
pub fn leave(){super::key_picker::cancel();STUDIO.with(|cell|{if let Ok(mut b)=cell.try_borrow_mut(){if let Some(s)=b.as_mut(){s.preview=None;if s.alive(){let _=s.send("preview-clear");}}}});}
pub fn stop(){super::key_picker::cancel();STUDIO.with(|cell|{if let Ok(mut b)=cell.try_borrow_mut(){if let Some(s)=b.as_mut(){s.close(s.state["available"]==true);}}});}
pub fn restore(p:&Path){let _=with(p,|s|s.recover_available(true));}
pub fn call_control(key:&str)->Result<String,String>{
    if !matches!(key,"freeze"|"resume"|"standby"){return Err("Unknown call control.".into());}
    STUDIO.with(|cell|{let mut b=cell.try_borrow_mut().map_err(|_|"Camera studio is busy.")?;let s=b.as_mut().ok_or("No calling app is connected.")?;
        let current=s.send("status")?;if current["consumers"].as_u64().unwrap_or(0)==0{return Err("No calling app is connected.".into());}
        s.send(key).map(|v|status(&v))
    })
}

pub(super) fn editor_fields()->Vec<(usize,String,String,String)>{
    STUDIO.with(|s|s.try_borrow().ok().and_then(|s|s.as_ref().filter(|studio|studio.view==View::Effects).map(|studio|{
        studio.rows.iter().enumerate().map(|(i,(key,_))|(i,key.clone(),label(key),display(&studio.draft[key]))).collect()
    })).unwrap_or_default())
}
pub(crate) fn choose_input(profile:&Path,list:&super::InputList,id:&str,name:&str)->Result<(),String>{
    with(profile,|s|s.choose_input(list,id,name))
}
pub(crate) fn input_labels()->(String,String){
    STUDIO.with(|cell|cell.try_borrow().ok().and_then(|slot|slot.as_ref().map(|s|{
        let camera=if !s.input.name.is_empty(){s.input.name.as_str()}else if s.input.device.is_empty(){"Choose camera…"}else{"Change camera…"};
        let format=if !s.input.format.is_empty(){s.input.format.clone()}else if s.input.mode<0{"Automatic".into()}else{format!("Format {}",s.input.mode)};
        (camera.into(),format)
    }))).unwrap_or_else(||("Choose camera…".into(),"Automatic".into()))
}
pub(crate) fn output_status()->&'static str{
    STUDIO.with(|slot|{
        let Ok(slot)=slot.try_borrow() else{return "Off"};
        let Some(st)=slot.as_ref().filter(|st|st.child.as_ref().is_some_and(|c|c.alive())) else{return "Off"};
        match st.snapshot["state"].as_str(){
            Some("idle")=>"Ready",Some("starting")=>"Starting",Some("live")=>"Live",
            Some("disabled"|"stopped")=>"Off",Some("frozen")=>"Frozen",Some("standby")=>"Standby",
            Some("error")=>"Error",_=>"Active",
        }
    })
}
pub(super) fn draft_state()->(bool,bool,String){
    STUDIO.with(|s|s.try_borrow().ok().and_then(|s|s.as_ref().map(|st|(st.child.as_ref().is_some_and(|c|c.alive()) && (st.state["available"]!=true || st.state["cameraEnabled"]==true),st.draft!=st.state["effects"]||st.assets!=st.state["assets"],st.input.device.clone()))).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selecting_a_camera_stages_the_change_until_a_live_switch_succeeds(){
        use super::super::InputList;
        let folder=std::env::temp_dir().join(format!("buddy-input-choice-{}-{}",std::process::id(),crate::core::now()));
        let mut st=Studio::load(&folder).unwrap();
        st.choose_input(&InputList::Cameras,"first","Desk camera").unwrap();
        st.choose_input(&InputList::Formats("first".into()),"4","720p").unwrap();
        st.choose_input(&InputList::Cameras,"first","Desk camera").unwrap();
        st.persist(st.current()).unwrap();assert_eq!(st.state["mode"],4);
        st.draft["mirrorOutput"]=true.into();
        let helper=r#"while ($line=[Console]::ReadLine()) { if ($line -eq 'stop'){break}; if($line.StartsWith('switch "next input" -1 ')){[Console]::WriteLine('{"ok":true,"state":"live"}')}else{[Console]::WriteLine('{"ok":false,"message":"Camera is busy."}')} }"#;
        let child=helper::Producer::start(Path::new("powershell.exe"),&["-NoProfile","-NonInteractive","-Command",helper]).unwrap();
        st.child=Some(helper::CameraSession::new(child));
        st.choose_input(&InputList::Cameras,"busy","Unavailable").unwrap();
        assert_eq!(st.commit_output(st.current(),true).unwrap_err(),"Camera is busy.");
        assert_eq!(st.state["device"],"first");assert_eq!(st.state["mode"],4);
        st.choose_input(&InputList::Cameras,"next input","Second camera").unwrap();
        assert_eq!(st.state["device"],"first");
        assert!(st.choose_input(&InputList::Formats("first".into()),"2","Old format").is_err());
        st.commit_output(st.current(),true).unwrap();
        assert_eq!(st.draft["mirrorOutput"],true);assert_ne!(st.state["effects"]["mirrorOutput"],true);
        st.close(false);
        let reopened=Studio::load(&folder).unwrap();
        assert_eq!(reopened.input.device,"next input");assert_eq!(reopened.input.name,"Second camera");assert_eq!(reopened.input.mode,-1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore="uses a private Windows desktop and the installed Buddy Camera component"]
    fn studio_preview_controls_render_the_requested_frame_inline(){
        use windows_sys::Win32::{Foundation::RECT,UI::WindowsAndMessaging::*};
        use crate::ui::wide;
        crate::island_capture_test::with_workflow_window(|profile,hwnd|unsafe{
            crate::with_ui(|ui|{ui.navigate("studio");});
            let pane=GetDlgItem(hwnd,3481);
            let click=|id|{let h=GetDlgItem(pane,id);assert!(!h.is_null());SendMessageW(h,BM_CLICK,0,0);};
            let verify=||{
                crate::with_ui(|ui|{
                    assert_eq!(ui.page,"studio");
                    assert!(!FindWindowExW(hwnd,std::ptr::null_mut(),wide("STATIC").as_ptr(),
                        wide("Camera preview updated.").as_ptr()).is_null(),"preview did not succeed");
                });
                assert!(FindWindowW(wide("BuddyWorkMarkupWindow").as_ptr(),std::ptr::null()).is_null());
            };
            let capture=||{
                let mut area=RECT::default();GetClientRect(pane,&mut area);
                crate::island_capture_test::render(pane,area)
            };
            let save=|name:&str,image:&image::RgbaImage|{
                if let Some(dir)=std::env::var_os("BUDDY_UI_CAPTURE_DIR"){
                    image.save(Path::new(&dir).join(name)).unwrap();
                }
            };
            click(3439); // Show preview, with output stopped.
            verify();
            save("studio-draft.png",&capture());
            with(profile,|s|{s.draft["standbyColor"]="#29cb6f".into();Ok(())}).unwrap();
            click(3436); // Standby section.
            click(3439);
            verify();
            let standby=capture();
            let near=|p:&image::Rgba<u8>,rgb:[u8;3]|(0..3).all(|i|p[i].abs_diff(rgb[i])<8);
            assert!(standby.pixels().filter(|p|near(p,[41,203,111])).count()>100,
                "the standby color should be painted in the Studio pane");
            save("studio-standby.png",&standby);

            // Simulate an active producer on machines without a physical input.
            // Each wire command returns a different color to catch swapped routes.
            let script=r#"Add-Type -AssemblyName System.Drawing
while ($line=[Console]::ReadLine()) {
    if ($line -eq 'stop') {break}
    $color=switch -Wildcard ($line) {
        'preview-draft * 0' {'#d05638'}
        'preview-draft * 1' {'#27aa9b'}
        'preview-camera' {'#ba5dc8'}
        'preview' {'#d4a442'}
        default {''}
    }
    if (!$color) {[Console]::WriteLine('{"ok":true}');continue}
    $bmp=New-Object System.Drawing.Bitmap 32,18
    $g=[Drawing.Graphics]::FromImage($bmp)
    $g.Clear([Drawing.ColorTranslator]::FromHtml($color))
    $ms=New-Object IO.MemoryStream
    $bmp.Save($ms,[Drawing.Imaging.ImageFormat]::Bmp)
    [Console]::WriteLine('{"ok":true,"preview":"data:image/bmp;base64,'+[Convert]::ToBase64String($ms.ToArray())+'"}')
    $ms.Dispose();$g.Dispose();$bmp.Dispose()
}"#;
            let producer=helper::Producer::start(Path::new("powershell.exe"),&["-NoProfile","-NonInteractive","-Command",script]).unwrap();
            with(profile,|s|{s.child=Some(helper::CameraSession::new(producer));Ok(())}).unwrap();
            for (action,rgb) in [("preview",[208,86,56]),("standby-preview",[39,170,155]),
                ("sample",[186,93,200]),("output-preview",[212,164,66])]{
                crate::with_ui(|ui|ui.run_action(action));
                verify();
                assert!(capture().pixels().filter(|p|near(p,rgb)).count()>100,"wrong frame for {action}");
            }
            crate::with_ui(|ui|{ui.navigate("home");ui.navigate("studio");});
            assert!(!capture().pixels().any(|p|near(p,[212,164,66])),"reopening Studio retained a camera frame");
            with(profile,|s|{s.close(false);Ok(())}).unwrap();
        });
    }

    #[test]
    fn slow_camera_status_leaves_the_ui_thread_available(){
        let root=std::env::temp_dir().join(format!("buddy-slow-camera-{}",std::process::id()));
        let mut studio=Studio::load(&root).unwrap();
        let script=r#"[void][Console]::ReadLine(); Start-Sleep -Milliseconds 1500; [Console]::WriteLine('{"ok":true,"state":"active","consumers":2}'); if ([Console]::ReadLine() -eq 'freeze') { [Console]::WriteLine('{"ok":true,"state":"frozen","consumers":2}') }; [void][Console]::ReadLine()"#;
        let producer=helper::Producer::start(Path::new("powershell.exe"),&["-NoProfile","-NonInteractive","-Command",script]).unwrap();
        studio.child=Some(helper::CameraSession::new(producer));
        let start=Instant::now();
        for _ in 0..10{assert_eq!(studio.poll_activity(true).unwrap()["state"],"stopped");}
        assert!(start.elapsed()<Duration::from_millis(750),"poll blocked the UI: {:?}",start.elapsed());
        while studio.poll_activity(false).unwrap()["consumers"]!=2{
            assert!(start.elapsed()<Duration::from_secs(12));
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(studio.send("freeze").unwrap()["state"],"frozen");
        studio.close(false);
    }
    #[test]
    fn asset_only_edits_can_be_applied_or_discarded(){
        let folder=std::env::temp_dir().join(format!("Buddy-camera-asset-test-{}",std::process::id()));
        let mut studio=Studio::load(&folder).unwrap();
        studio.assets["logo"]="test-logo.png".into();
        STUDIO.with(|state| {
            let previous=state.replace(Some(studio));
            assert!(draft_state().1,"a staged image changes the draft");
            let mut slot=state.borrow_mut();let st=slot.as_mut().unwrap();st.assets=st.state["assets"].clone();drop(slot);
            assert!(!draft_state().1,"discarding the image restores the saved draft");
            state.replace(previous);
        });
    }
}
