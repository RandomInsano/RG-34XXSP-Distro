#!/usr/bin/env python3
"""Cuts each console out of its photo.  cut.py FOLDER     writes FOLDER/cut/ID.png. Needs Pillow. Next: art.py"""
import pathlib,sys
from PIL import Image,ImageDraw,ImageFilter,ImageChops
PHOTOS=pathlib.Path(__file__).with_name('photos'); CUT=pathlib.Path(sys.argv[1])/'cut'; CUT.mkdir(parents=True,exist_ok=True)
M=dict(nes='NES-Console-Set',snes='SNES-Mod1-Console-Set',gen='Sega-Genesis-Mod1-Set',gb='Game-Boy-FL',gba='Nintendo-Game-Boy-Advance-Purple-FL',n64='N64-Console-Set',gg='Sega-Game-Gear-WB',psx='PSX-Console-wController',gbc='Nintendo-Game-Boy-Color-FL',sms='Sega-Master-System-Set',scd='Sega-CD-Model2-Set',tg16='TurboGrafx16-Console-Set',a26='Atari-2600-Wood-4Sw-Set',lynx='Atari-Lynx-I-Handheld',ngpc='Neo-Geo-Pocket-Color-Anthra-Left',ws='WonderSwan-Black-Left',vb='Virtual-Boy-Set',nds='Nintendo-DS-Fat-Blue',arc='Sega_astro_city_candy_cab')
M['32x']='Sega-Genesis-Model2-32X'
CAB=[(15,160),(22,128),(48,58),(64,28),(98,12),(440,22),(460,45),(494,152),(592,582),(700,648),(709,690),(700,716),(592,762),(572,770),(555,940),(185,1064),(150,1040),(105,890),(75,650),(45,420)]
for k,f in M.items():
    im=Image.open(PHOTOS/(f+'.webp')).convert('RGBA'); rgb=im.convert('RGB')
    if k=='arc':
        m=Image.new('L',im.size,0); ImageDraw.Draw(m).polygon(CAB,fill=255); im.putalpha(m.filter(ImageFilter.GaussianBlur(1)))
    elif im.getchannel('A').getextrema()[0]==255:
        w,h=im.size; b=Image.new('RGB',(w+20,h+20),'white'); b.paste(rgb,(10,10)); ImageDraw.floodfill(b,(0,0),(255,0,255),thresh=48)
        r,g,bl=b.split(); hit=ImageChops.multiply(ImageChops.multiply(r.point(lambda v:255*(v==255)),g.point(lambda v:255*(v==0))),bl.point(lambda v:255*(v==255)))
        lo=ImageChops.darker(ImageChops.darker(*rgb.split()[:2]),rgb.split()[2]).point(lambda v:255*(v>=253)).filter(ImageFilter.MinFilter(5)).filter(ImageFilter.MaxFilter(5))
        m=ImageChops.invert(ImageChops.lighter(hit.crop((10,10,w+10,h+10)),lo)).filter(ImageFilter.MinFilter(5)).filter(ImageFilter.GaussianBlur(.8)); im.putalpha(m)
    im.crop(im.getchannel('A').point(lambda v:255*(v>40)).getbbox()).save(CUT/(k+'.png'))
