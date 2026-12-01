use super::*;

fn dib(width:i32,height:i32)->BITMAPINFO{
    let mut info=BITMAPINFO::default();info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>()as _,biWidth:width,
        biHeight:-height,biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()};info
}

pub(crate) struct Picture{width:i32,height:i32,pixels:Vec<u8>,transparent:bool}
impl Picture{
    pub(crate) fn new(image:image::RgbaImage)->Self{
        let (width,height)=image.dimensions();let mut pixels=image.into_raw();
        let mut transparent=false;
        for px in pixels.chunks_exact_mut(4){px.swap(0,2);transparent|=px[3]<255;}
        Self{width:width as i32,height:height as i32,pixels,transparent}
    }
    pub(crate) fn draw(&self,dc:HDC,r:RECT,cover:bool,bg:u32){
        let w=r.right-r.left;let h=r.bottom-r.top;if w<=0||h<=0{return}
        // Center-crop the source rectangle, retaining the image's aspect ratio.
        let (mut sx,mut sy,mut sw,mut sh)=(0,0,self.width,self.height);
        let (mut dx,mut dy,mut dw,mut dh)=(r.left,r.top,w,h);
        if cover{
            if w*sh>h*sw{sh=(sw*h/w).max(1);sy=(self.height-sh)/2;}else{sw=(sh*w/h).max(1);sx=(self.width-sw)/2;}
        }else if w*sh>h*sw{dw=(h*sw/sh).max(1);dx+=(w-dw)/2}else{dh=(w*sh/sw).max(1);dy+=(h-dh)/2}
        let blended;
        let data=if self.transparent{
            let mut rgb=self.pixels.clone();let backdrop=[(bg>>16)as u8,(bg>>8)as u8,bg as u8];
            for p in rgb.chunks_exact_mut(4){for j in 0..3{p[j]=((p[j]as u32*p[3]as u32+backdrop[j]as u32*(255-p[3]as u32)+127)/255)as u8;}}blended=rgb;&blended
        }else{&self.pixels};
        unsafe{let mode=SetStretchBltMode(dc,HALFTONE);SetBrushOrgEx(dc,0,0,null_mut());
            StretchDIBits(dc,dx,dy,dw,dh,sx,sy,sw,sh,data.as_ptr().cast(),&dib(self.width,self.height),DIB_RGB_COLORS,SRCCOPY);SetStretchBltMode(dc,mode);}
    }
}
