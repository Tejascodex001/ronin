# Makes the app's lighter copy of the model: roughness maps at half size, single-colour pictures at 8 px. The original file is not changed.
import json,struct,io,sys
from PIL import Image
b=open(sys.argv[1],'rb').read();n=struct.unpack('<I',b[12:16])[0];j=json.loads(b[20:20+n]);bo=28+n
half={j['textures'][m['pbrMetallicRoughness']['metallicRoughnessTexture']['index']]['source'] for m in j['materials'] if 'metallicRoughnessTexture' in m.get('pbrMetallicRoughness',{})}
new={}
for i,im in enumerate(j['images']):
    v=j['bufferViews'][im['bufferView']];o=bo+v.get('byteOffset',0);p=Image.open(io.BytesIO(b[o:o+v['byteLength']]));c=p.convert('RGBA')
    flat=all(hi-lo<=2 for lo,hi in c.getextrema())
    if not flat and i not in half: continue
    s=8 if flat else 512;q=p.convert('RGBA' if p.mode in('LA','P') else 'RGB').resize((s,s),Image.LANCZOS);x=io.BytesIO();q.save(x,'PNG');new[im['bufferView']]=x.getvalue();im['mimeType']='image/png';print(i,'->',s)
out=bytearray()
for i,v in enumerate(j['bufferViews']):
    o=bo+v.get('byteOffset',0);d=new.get(i,b[o:o+v['byteLength']]);out+=b'\0'*(-len(out)%4);v['byteOffset']=len(out);v['byteLength']=len(d);out+=d
out+=b'\0'*(-len(out)%4);j['buffers'][0]['byteLength']=len(out);h=json.dumps(j,separators=(',',':')).encode();h+=b' '*(-len(h)%4)
open(sys.argv[2],'wb').write(struct.pack('<4sIIII',b'glTF',2,28+len(h)+len(out),len(h),0x4E4F534A)+h+struct.pack('<II',len(out),0x004E4942)+out)
