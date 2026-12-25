import * as T from 'three'
// Flat two-tone shading with an ink line, to sit beside Humanoit's anime face.
export const light=new T.Vector3(-.35,.75,.62).normalize()
const vert=`
  attribute vec3 smoothN;attribute vec3 tangentDir;attribute vec2 st;
  varying vec3 vN,vT,vP,vL;varying vec2 vS;
  void main(){vL=position;vS=st;vN=normalize(normalMatrix*smoothN);vT=normalize(mat3(modelViewMatrix)*tangentDir);
    vec4 p=modelViewMatrix*vec4(position,1.);vP=p.xyz;gl_Position=projectionMatrix*p;}`
export function toon({color,shade,body='',decl='',uniforms={},...rest}){
  return new T.ShaderMaterial({side:T.DoubleSide,...rest,
    uniforms:{base:{value:new T.Color(color)},shade:{value:new T.Color(shade)},light:{value:light},...uniforms},
    vertexShader:vert,
    fragmentShader:`uniform vec3 base,shade,light;varying vec3 vN,vT,vP,vL;varying vec2 vS;${decl}
      float hash(float x){return fract(sin(x*91.7)*4371.3);}
      float noise(float x){float i=floor(x),f=fract(x);f=f*f*(3.-2.*f);return mix(hash(i),hash(i+1.),f);}
      void main(){vec3 n=normalize(vN),L=normalize(mat3(viewMatrix)*light),V=normalize(-vP);
        float nl=dot(n,L);vec3 lit=base,dark=shade;float k=smoothstep(.06,.2,nl);vec3 color=mix(dark,lit,k);
        ${body}
        gl_FragColor=vec4(color,1.);
        #include <colorspace_fragment>
      }`})
}
export function ink(color='#3a1722',width=.0042){
  return new T.ShaderMaterial({side:T.BackSide,uniforms:{c:{value:new T.Color(color)},w:{value:width}},
    vertexShader:`attribute vec3 hullN;uniform float w;void main(){vec4 p=modelViewMatrix*vec4(position+hullN*w,1.);p.z-=.004;gl_Position=projectionMatrix*p;}`,
    fragmentShader:`uniform vec3 c;void main(){gl_FragColor=vec4(c,1.);
      #include <colorspace_fragment>
    }`})
}
export function finish(g,n=null,t=null,s=null){
  g.computeVertexNormals();const c=g.attributes.position.count
  g.setAttribute('hullN',g.attributes.normal.clone())
  g.setAttribute('smoothN',n?new T.Float32BufferAttribute(n,3):g.attributes.normal.clone())
  g.setAttribute('tangentDir',new T.Float32BufferAttribute(t??new Float32Array(c*3).fill(.577),3))
  g.setAttribute('st',new T.Float32BufferAttribute(s??new Float32Array(c*2),2))
  return g
}
