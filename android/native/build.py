"""Build the two freestanding JNI input functions with Rust 1.85.
Prefer the standard ELF linker. The fallback is strictly limited to self-contained
PIC leaf functions with no references, imports, initializers or relocations.
"""
from pathlib import Path
import os, shutil, struct, subprocess, tempfile

root = Path(__file__).resolve().parents[2]
tool = root/'.tools'
rustc = tool/'bin/rustc.exe'
local = rustc.exists()
if not local:
    rustc = 'rustc'
out = root/'android/app/src/main/jniLibs'
targets = {
    'arm64-v8a': ('aarch64-linux-android',183),
    'armeabi-v7a': ('armv7-linux-androideabi',40),
    'x86_64': ('x86_64-linux-android',62),
    'x86': ('i686-linux-android',3),
}
soname = 'libcrown_input.so'
prefix = 'Java_dev_crownsoid_Input_'
def align(n,a=16):
    return (n+a-1)//a*a

def leaf_library(obj, arch):
    data = obj.read_bytes()
    assert data[:4]==b'\x7fELF' and data[5]==1
    large=data[4]==2
    word='Q' if large else 'I'
    w=8 if large else 4
    def pack(pattern,*values):return struct.pack('<'+pattern,*values)
    eh='16sHHI'+word*3+'IHHHHHH'
    ph='IIQQQQQQ' if large else 'IIIIIIII'
    sh='II'+word*4+'II'+word*2
    sym='IBBHQQ' if large else 'IIIBBH'
    header=struct.unpack_from('<'+eh,data)
    assert header[1:3]==(1,arch)
    sections=[struct.unpack_from('<'+sh,data,header[6]+i*header[11]) for i in range(header[12])]
    def section(index):
        s=sections[index]
        return data[s[4]:s[4]+s[5]]
    def string(tab,idx):
        return tab[idx:].split(b'\0',1)[0].decode()
    functions={}
    for s in sections:
        if s[1]!=2:continue
        strings=section(s[6])
        for symdata in struct.iter_unpack('<'+sym,data[s[4]:s[4]+s[5]]):
            name,info,_,index,value,size=symdata if large else (symdata[0],*symdata[3:],*symdata[1:3])
            if info>>4==1 and index==0:raise ValueError("undefined symbol")
            if info!=18:continue
            assert all(t[7]!=index or t[1] not in (4,9) or not t[5] for t in sections)
            assert sections[index][2]&4 and value in (0,1) and size>0
            functions[string(strings,name)]=(section(index)[:size],value)
    assert set(functions)=={prefix+'keyboard',prefix+'pad'}
    e,p,h,y=[struct.calcsize('<'+x) for x in (eh,ph,sh,sym)]
    image=bytearray(align(e+3*p))
    sec=[bytes(h)]
    names=bytearray(b'\0')
    def add(name,typ,flags,blob,link=0,info=0,alignment=1,entsize=0):
        image.extend(bytes(align(len(image),alignment)-len(image)))
        offset=len(image)
        sec.append(pack(sh,len(names),typ,flags,offset if flags else 0,offset,len(blob),link,info,alignment,entsize))
        names.extend(name.encode()+b'\0')
        image.extend(blob)
        return offset
    code=bytearray()
    dynstr=bytearray(b'\0'+soname.encode()+b'\0')
    symbols=bytearray(y)
    for name,(binary,thumb) in sorted(functions.items()):
        value=len(image)+len(code)+thumb
        fields=(len(dynstr),18,0,1,value,len(binary)) if large else (len(dynstr),value,len(binary),18,0,1)
        symbols.extend(pack(sym,*fields))
        dynstr.extend(name.encode()+b'\0')
        code.extend(binary)
        code.extend(bytes(align(len(code))-len(code)))
    add('.text',1,6,code,alignment=16)
    strings=add('.dynstr',3,2,dynstr)
    syms=add('.dynsym',11,2,symbols,2,1,w,y)
    hashes=add('.hash',5,2,pack('6I',1,3,1,0,2,0),3,0,4,4)
    dyn=b''.join(pack(word*2,k,v) for k,v in [(14,1),(4,hashes),(5,strings),(6,syms),(10,len(dynstr)),(11,y),(0,0)])
    dynamic=add('.dynamic',6,2,dyn,2,0,w,w*2)
    end=len(image)
    add('.shstrtab',3,0,names+b'.shstrtab\0')
    image.extend(bytes(align(len(image))-len(image)))
    image[:e]=pack(eh,data[:16],3,arch,1,0,e,len(image),header[7],e,p,3,h,len(sec),6)
    for i,(kind,flags,start,n,a) in enumerate([(1,5,0,end,16384),(2,4,dynamic,len(dyn),w),(0x6474e551,6,0,0,16)]):
        fields=(kind,flags,start,start,start,n,n,a) if large else (kind,start,start,start,n,n,flags,a)
        image[e+i*p:e+(i+1)*p]=pack(ph,*fields)
    return image+b''.join(sec)

if __name__=='__main__':
    env=dict(os.environ,RUSTC_BOOTSTRAP='crown_input')
    base=[str(rustc),'--edition','2021','--crate-name','crown_input','android/native/input.rs']
    if local:base+=['--sysroot','.tools']
    linker=shutil.which('ld.lld')
    for abi,(target,arch) in targets.items():
        folder=out/abi
        folder.mkdir(parents=True,exist_ok=True)
        with tempfile.TemporaryDirectory(dir=root/'android/native') as temp:
            obj=Path(temp)/'input.o'
            subprocess.run(base+['--cfg','freestanding','--target',target,'--crate-type','lib','--emit=obj',
                '-C','opt-level=2','-Zno-jump-tables','-C','panic=abort','-C','relocation-model=pic','-o',str(obj)],
                check=True,cwd=root,env=env)
            lib=folder/soname
            if linker:
                subprocess.run([linker,'-shared','--no-undefined','-soname',soname,'-z','max-page-size=16384','-z','noexecstack',str(obj),'-o',str(lib)],check=True)
            else:
                lib.write_bytes(leaf_library(obj,arch))
            print(abi,lib.stat().st_size)

