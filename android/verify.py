"""Offline package checks. Does not replace assembling and running on Android."""
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET

main=Path(__file__).resolve().parent/'app/src/main'
gradle=(main.parents[1]/'build.gradle').read_text(encoding='utf-8')
assert re.search(r'(?m)^\s*minSdk\s+28\s*$',gradle), 'Android 9 (API 28) required'
ns='{http://schemas.android.com/apk/res/android}'
manifest=ET.parse(main/'AndroidManifest.xml')
features={t.get(ns+'name'):t.get(ns+'required') for t in manifest.findall('uses-feature')}
for feature in ['android.software.leanback','android.hardware.touchscreen','android.hardware.gamepad']:
    assert features[feature]=='false',feature
app=manifest.find('application')
activity=app.find('activity')
assert activity.get(ns+'exported')=='true'
categories={tag.get(ns+'name') for tag in activity.findall('intent-filter/category')}
for mode in ['LAUNCHER','LEANBACK_LAUNCHER']:
    assert 'android.intent.category.'+mode in categories
for name,size in [('icon',(96,96)),('banner',(320,180))]:
    assert app.get(ns+name)=='@drawable/'+name
    png=(main/'res/drawable-xhdpi'/(name+'.png')).read_bytes()
    assert png[:8]==b'\x89PNG\r\n\x1a\n' and struct.unpack_from('>II',png,16)==size
print('Phone/TV manifest and resources OK')

for arch,machine in [('arm64-v8a',183),('armeabi-v7a',40),('x86',3),('x86_64',62)]:
    lib=(main/'jniLibs'/arch/'libcrown_input.so').read_bytes()
    assert lib[:4]==b'\x7fELF' and lib[5]==1
    big=lib[4]==2
    word='Q' if big else 'I'
    header=struct.unpack_from('<16sHHI'+word*3+'IHHHHHH',lib)
    assert header[1:3]==(3,machine)
    segments=[struct.unpack_from('<'+('IIQQQQQQ' if big else 'IIIIIIII'),lib,header[5]+header[9]*i) for i in range(header[10])]
    assert any(t[0]==2 for t in segments)
    for t in segments:
        if t[0]==1:
            assert t[-1]>=16384
            assert (t[1 if big else 6]&3)!=3
    sections=[struct.unpack_from('<II'+word*4+'II'+word*2,lib,header[6]+i*header[11]) for i in range(header[12])]
    dyn=next(s for s in sections if s[1]==11)
    names=sections[dyn[6]]
    strings=lib[names[4]:names[4]+names[5]]
    found=set()
    for offset in range(dyn[4],dyn[4]+dyn[5],dyn[-1]):
        s=struct.unpack_from('<'+('IBBHQQ' if big else 'IIIBBH'),lib,offset)
        name=strings[s[0]:].split(b'\0',1)[0].decode()
        if name.startswith('Java_dev_crownsoid_Input_'):
            info,section,value,size=(s[1],s[3],s[4],s[5]) if big else (s[3],s[5],s[1],s[2])
            text=sections[section]
            assert info==18 and text[2]&4 and size>0
            assert text[3]<=(value&~1) and (value&~1)+size<=text[3]+text[5]
            found.add(name.split('_')[-1])
    assert found=={'keyboard','pad'}
    print(arch,'ELF / JNI OK')
