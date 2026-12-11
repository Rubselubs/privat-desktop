import sys, numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
W,H = 3840,2160
SS = 2  # supersampling for HUD
BX, BY = 192, 108          # border (5% each side = 10% total)
def tone(src):
    im = Image.open(src).convert("RGB")
    iw, ih = W-2*BX, H-2*BY
    # cover-fit
    r = max(iw/im.width, ih/im.height)
    im = im.resize((round(im.width*r), round(im.height*r)), Image.LANCZOS)
    l = (im.width-iw)//2; t = (im.height-ih)//2
    im = im.crop((l,t,l+iw,t+ih))
    a = np.asarray(im).astype(np.float32)/255
    luma = a@np.array([0.2126,0.7152,0.0722],np.float32)
    mx = a.max(axis=2)
    v = 0.6*luma + 0.4*mx
    v = np.clip(v,0,1)
    # local contrast so the dark creature and car keep their shape
    bl = np.asarray(Image.fromarray((v*255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(18))).astype(np.float32)/255
    v = np.clip(v + 0.9*(v-bl), 0, 1)
    v = v**1.65
    # vignette inside the image box
    yy,xx = np.mgrid[0:ih,0:iw].astype(np.float32)
    d = np.sqrt(((xx-iw/2)/(iw/2))**2*0.8 + ((yy-ih/2)/(ih/2))**2*0.9)
    v *= np.clip(1.12-0.35*d**2,0.45,1)
    return np.clip(v*0.97,0,1)

def font(sz, bold=False):
    p = "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf" if bold else "/usr/share/fonts/opentype/inter/Inter-Medium.otf"
    return ImageFont.truetype(p, sz*SS)

def hud():
    """Returns (value, alpha) arrays for the frame layer at W x H."""
    S=SS; w,h = W*S,H*S
    val = Image.new("L",(w,h),0); alp = Image.new("L",(w,h),0)
    dv, da = ImageDraw.Draw(val), ImageDraw.Draw(alp)
    def poly(pts, v, a=255, width=None, fill=False):
        pts=[(x*S,y*S) for x,y in pts]
        if fill:
            dv.polygon(pts, fill=v); da.polygon(pts, fill=a)
        else:
            dv.line(pts+[pts[0]] if width and width<0 else pts, fill=v, width=abs(width)*S, joint="curve")
            da.line(pts+[pts[0]] if width and width<0 else pts, fill=a, width=abs(width)*S, joint="curve")
    def rect(x0,y0,x1,y1,v,a=255):
        dv.rectangle([x0*S,y0*S,x1*S,y1*S],fill=v); da.rectangle([x0*S,y0*S,x1*S,y1*S],fill=a)
    def text(x,y,s,sz,v,anchor="la",bold=False,a=255,sp=0):
        f=font(sz,bold)
        if sp:
            # letter spacing
            tw = sum(f.getlength(c) for c in s)+sp*S*(len(s)-1)
            if anchor[0]=="m": x -= tw/S/2
            elif anchor[0]=="r": x -= tw/S
            cx=x*S
            for c in s:
                dv.text((cx,y*S),c,font=f,fill=v,anchor="l"+anchor[1]); da.text((cx,y*S),c,font=f,fill=a,anchor="l"+anchor[1])
                cx += f.getlength(c)+sp*S
        else:
            dv.text((x*S,y*S),s,font=f,fill=v,anchor=anchor); da.text((x*S,y*S),s,font=f,fill=a,anchor=anchor)
    # frame band: everything outside the image box is opaque dark
    rect(0,0,W,BY,14); rect(0,H-BY,W,H,14); rect(0,0,BX,H,14); rect(W-BX,0,W,H,14)
    ix0,iy0,ix1,iy1 = BX,BY,W-BX,H-BY
    c=34  # chamfer
    # cut chamfered corners of the image box (fill dark triangles)
    for (x,y,sx,sy) in [(ix0,iy0,1,1),(ix1,iy0,-1,1),(ix0,iy1,1,-1),(ix1,iy1,-1,-1)]:
        poly([(x,y),(x+sx*c,y),(x,y+sy*c)],14,fill=True)
    # inner border line (chamfered)
    box=[(ix0+c,iy0),(ix1-c,iy0),(ix1,iy0+c),(ix1,iy1-c),(ix1-c,iy1),(ix0+c,iy1),(ix0,iy1-c),(ix0,iy0+c)]
    poly(box,150,width=-3)
    # outer border line
    o=34; oc=50
    ob=[(o+oc,o),(W-o-oc,o),(W-o,o+oc),(W-o,H-o-oc),(W-o-oc,H-o),(o+oc,H-o),(o,H-o-oc),(o,o+oc)]
    poly(ob,90,width=-2)
    # corner brackets on the image box (bright, thick)
    L=150
    for (x,y,sx,sy) in [(ix0,iy0,1,1),(ix1,iy0,-1,1),(ix0,iy1,1,-1),(ix1,iy1,-1,-1)]:
        poly([(x+sx*(c+L),y-sy*10),(x+sx*(c+6),y-sy*10),(x-sx*10,y+sy*(c+6)),(x-sx*10,y+sy*(c+L))],255,width=6)
    # ticks along top & bottom band
    for x in range(ix0+260, ix1-259, 24):
        big = (x-ix0-260)%240==0
        hh = 16 if big else 8
        rect(x-1,BY-26-hh,x+1,BY-26,120 if big else 70)
        rect(x-1,H-BY+26,x+1,H-BY+26+hh,120 if big else 70)
    # side meters (left/right): segmented bars
    import random; random.seed(7)
    for side in (0,1):
        x0 = 70 if side==0 else W-70-56
        for i in range(34):
            y = 420 + i*40
            lv = random.random()
            n = 1+int(lv*4)
            for k in range(4):
                xx = x0 + k*15
                rect(xx,y,xx+10,y+22, 175 if k<n else 40)
        # vertical rail
        rx = BX-36 if side==0 else W-BX+36
        rect(rx-1,300,rx+1,H-300,90)
        rect(rx-4,300,rx+4,340,220); rect(rx-4,H-340,rx+4,H-300,220)
    # top-left title
    text(ix0+60, BY/2+4, "J.A.R.V.I.S", 40, 255, "lm", bold=True, sp=10)
    text(ix0+420, BY/2+4, "SHADOW PROTOCOL  //  GT-86", 22, 150, "lm", sp=5)
    # top-right status
    text(ix1-60, BY/2+4, "SYS ONLINE  ◆  STANDBY", 24, 190, "rm", sp=6)
    # bottom labels
    text(ix0+60, H-BY/2, "PRIVAT DESKTOP", 22, 150, "lm", sp=6)
    text(ix1-60, H-BY/2, "NEURAL LINK  ▮▮▮▮▯  84%", 22, 150, "rm", sp=5)
    # top center notch
    cx=W//2
    poly([(cx-420,iy0-2),(cx-380,iy0-40),(cx+380,iy0-40),(cx+420,iy0-2)],200,width=3)
    # bottom center notch (clock lives here in the .scr)
    poly([(cx-300,iy1+2),(cx-262,iy1+40),(cx+262,iy1+40),(cx+300,iy1+2)],200,width=3)
    # corner rings on the outer band
    for (x,y) in [(BX/2+4,BY/2+4),(W-BX/2-4,BY/2+4),(BX/2+4,H-BY/2-4),(W-BX/2-4,H-BY/2-4)]:
        r=30
        dv.ellipse([(x-r)*S,(y-r)*S,(x+r)*S,(y+r)*S],outline=200,width=3*S); da.ellipse([(x-r)*S,(y-r)*S,(x+r)*S,(y+r)*S],outline=255,width=3*S)
        r=12
        dv.ellipse([(x-r)*S,(y-r)*S,(x+r)*S,(y+r)*S],fill=255); da.ellipse([(x-r)*S,(y-r)*S,(x+r)*S,(y+r)*S],fill=255)
    val=val.resize((W,H),Image.LANCZOS); alp=alp.resize((W,H),Image.LANCZOS)
    # glow: blur of bright lines added to value
    vb = np.asarray(val).astype(np.float32)/255; ab=np.asarray(alp).astype(np.float32)/255
    bright = Image.fromarray((np.clip(vb-0.5,0,1)*2*255*ab).astype(np.uint8)).filter(ImageFilter.GaussianBlur(10))
    return vb, ab, np.asarray(bright).astype(np.float32)/255

def compose(src):
    img = tone(src)
    full = np.zeros((H,W),np.float32)
    full[BY:H-BY,BX:W-BX] = img
    # subtle gradient in band
    vb, ab, glow = hud()
    out = full*(1-ab) + vb*ab
    out = np.clip(out + glow*0.35, 0, 1)
    return out

def lut(hexc):
    C = np.array([int(hexc[i:i+2],16)/255 for i in (1,3,5)],np.float32)
    t = np.linspace(0,1,256,dtype=np.float32)[:,None]
    a = C*0.40*(np.clip(t/0.55,0,1)**1.5)
    b = C*0.40 + (C-C*0.40)*np.clip((t-0.55)/0.35,0,1)
    c = C + (np.minimum(C*0+1,C+0.0)*0+ (1-C)*0.55)*np.clip((t-0.9)/0.1,0,1)
    o = np.where(t<0.55,a,np.where(t<0.9,b,c)) + C*0.012
    return (np.clip(o,0,1)*255).astype(np.uint8)

if __name__=="__main__":
    src, outdir = sys.argv[1], sys.argv[2]
    v = compose(src)
    g = (v*255+0.5).astype(np.uint8)
    Image.fromarray(g,"L").save(f"{outdir}/verdi.jpg", quality=92)
    for name,hx in [("rod","ff3347")]+[(a.split("=")[0],a.split("=")[1]) for a in sys.argv[3:]]:
        Image.fromarray(lut("#"+hx)[g]).save(f"{outdir}/jarvis-{name}.jpg", quality=93, subsampling=0)
# usage extra: python gen.py src outdir [name=hex...]; verdi.jpg is the embedded map for the .scr
