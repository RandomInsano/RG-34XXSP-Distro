#!/usr/bin/env python3
"""Reduces the consoles that cut.py cut out to a few tones, and colours them.  art.py FOLDER     reads FOLDER/cut/ID.png and
writes FOLDER/tiles/ID.png, 320x176. Needs Pillow. Next: ../src/draw/consoles/make.py FOLDER/tiles"""
import pathlib,sys
from PIL import Image,ImageDraw,ImageFilter,ImageChops
WORK=pathlib.Path(sys.argv[1]); (WORK/'tiles').mkdir(parents=True,exist_ok=True)
ART=[['#23507a','#183a5c','#0f2840'],['#7a2f3a','#5a1f2b','#3c131d'],['#2d6148','#1f4735','#133024'],['#5b3f86','#432c66','#2c1c46'],['#7a5220','#5b3b14','#3d270b'],['#1f5f68','#15454d','#0c2e34']]
IDS='nes snes gen gb gba n64 gg psx gbc sms scd 32x tg16 a26 lynx ngpc ws vb nds arc'.split()
# neighbours on the page differ, up, down and sideways
PAL=[1,3,0,2,3,5,4,0,5,1,0,3,5,4,2,3,5,1,0,4]
assert all(PAL[i]!=PAL[i+d] for d in(1,2) for i in range(20-d))
hx=lambda s:tuple(int(s[i:i+2],16) for i in(1,3,5)); mix=lambda a,b,t:tuple(round(x+(y-x)*t) for x,y in zip(a,b))
W,H=320,176; BW=204; CREAM=(255,236,204)
def art(k,p):
    a,b,c=[hx(x) for x in ART[p]]; S=3; t=Image.new('RGB',(W*S,H*S),c); d=ImageDraw.Draw(t)
    d.rectangle((0,H*S*.46,W*S,H*S*.74),fill=b); d.rectangle((0,H*S*.74,W*S,H*S),fill=a)
    t=t.resize((W,H),Image.LANCZOS)
    im=Image.open(WORK/'cut'/(k+'.png')); K=3; z=min(BW/im.width,152/im.height)*K; im=im.resize((round(im.width*z),round(im.height*z)),Image.LANCZOS); A=im.getchannel('A'); g=im.convert('RGB').convert('L').filter(ImageFilter.MedianFilter(7))
    h=g.histogram(A.point(lambda v:255*(v>200))); n=sum(h); cum=0; q={}
    for v in range(256):
        cum+=h[v]
        for f in(.03,.5,.97):
            if f not in q and cum>=n*f: q[f]=v
    lo,mid,hi=q[.03],q[.5],max(q[.97],q[.03]+30)
    import math
    m=min(.9,max(.1,(mid-lo)/(hi-lo))); goal=.47+.17*(mid/255); gm=math.log(goal)/math.log(m)
    ramp=[mix(c,(6,7,10),.72),mix(c,(6,7,10),.1),mix(a,b,.2),mix(a,CREAM,.34),mix(a,CREAM,.66),CREAM]
    lut=[]
    for v in range(256):
        u=min(1,max(0,(v-lo)/(hi-lo)))**gm; lut.append(ramp[min(5,int(u*6))])
    col=Image.merge('RGB',[g.point([l[i] for l in lut]) for i in range(3)])
    col=col.convert('RGBA'); col.putalpha(A); bg=Image.new('RGBA',im.size); im=col.convert('RGBa').resize((round(im.width/K),round(im.height/K)),Image.LANCZOS).convert('RGBA'); col=im; A=im.getchannel('A')
    pos=(W-10-im.width,H-8-im.height)
    if im.width<130: pos=(W-34-im.width,H-8-im.height)
    t.paste(col,pos,A); return t
if __name__=='__main__':
    for i,k in enumerate(IDS): art(k,PAL[i]).save(WORK/'tiles'/(k+'.png'))
