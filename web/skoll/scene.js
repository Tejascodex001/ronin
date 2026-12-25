import * as T from 'three'
import {EffectComposer} from 'three/addons/postprocessing/EffectComposer.js'
import {RenderPass} from 'three/addons/postprocessing/RenderPass.js'
import {UnrealBloomPass} from 'three/addons/postprocessing/UnrealBloomPass.js'
import {OutputPass} from 'three/addons/postprocessing/OutputPass.js'
import {ShaderPass} from 'three/addons/postprocessing/ShaderPass.js'
import {createSkoll,studio} from './skoll.js'
const q=new URLSearchParams(location.search),num=(k,d)=>+(q.get(k)??d)
const r=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});r.setPixelRatio(2);r.setSize(innerWidth,innerHeight);document.body.append(r.domElement)
r.toneMapping=T.ACESFilmicToneMapping;r.toneMappingExposure=num('exp',1.05)
const scene=new T.Scene();scene.environment=studio(r);scene.background=new T.Color('#07070b')
const cam=new T.PerspectiveCamera(num('fov',24),innerWidth/innerHeight,.1,60),a=num('yaw',24)*Math.PI/180,d=num('d',8.7),y=num('y',.42)
cam.position.set(Math.sin(a)*d,y+num('up',-.5),Math.cos(a)*d);cam.lookAt(0,y,0)
const t0=performance.now(),her=createSkoll(num('h',.0062));console.log('built in',Math.round(performance.now()-t0),'ms');scene.add(her.group);her.set({jaw:num('jaw',0),power:num('p',1)});her.group.rotation.x=num('nod',.10)
const key=new T.DirectionalLight('#dfe6ff',1.6);key.position.set(-3,5,4);scene.add(key);const rim=new T.DirectionalLight('#ff6a2a',3);rim.position.set(4,1.5,-3);scene.add(rim)
// The eclipse behind it.
const sun=new T.Mesh(new T.PlaneGeometry(9,9),new T.ShaderMaterial({transparent:true,depthWrite:false,vertexShader:'varying vec2 u;void main(){u=uv*9.-4.5;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
 fragmentShader:`varying vec2 u;float h(float x){return fract(sin(x*127.1)*43758.5);}float n(float x){float i=floor(x),f=fract(x);f=f*f*(3.-2.*f);return mix(h(i),h(i+1.),f);}
 void main(){float r=length(u),a=atan(u.y,u.x)+3.1416;float R=1.52,o=max(0.,r-R);float ray=.55+.45*n(a*9.)+.3*n(a*31.);
 float c=step(R,r)*(1.5*exp(-o*26.)+.34*ray*exp(-o*3.2)+.05*exp(-o*.9));float side=.55+.45*sin(a+2.2);
 gl_FragColor=vec4(mix(vec3(1.,.17,.03),vec3(1.,.62,.28),exp(-o*14.))*c*side,1.);if(r<R)gl_FragColor=vec4(.004,.004,.007,1.);
 #include <tonemapping_fragment>
 #include <colorspace_fragment>
}`}));sun.position.set(-Math.sin(a)*1.9,.62,-Math.cos(a)*1.9);sun.quaternion.copy(cam.quaternion);sun.renderOrder=-1;scene.add(sun)
const target=new T.WebGLRenderTarget(innerWidth*2,innerHeight*2,{type:T.HalfFloatType,samples:4}),c=new EffectComposer(r,target);c.setPixelRatio(2);c.setSize(innerWidth,innerHeight)
c.addPass(new RenderPass(scene,cam))
// One bad pixel would otherwise be smeared over the whole picture by the glow.
c.addPass(new ShaderPass({uniforms:{tDiffuse:{value:null}},vertexShader:'varying vec2 u;void main(){u=uv;gl_Position=vec4(position.xy,0.,1.);}',fragmentShader:'uniform sampler2D tDiffuse;varying vec2 u;void main(){vec3 c=texture2D(tDiffuse,u).rgb;gl_FragColor=vec4(dot(c,vec3(1.))<1e4?clamp(c,0.,40.):vec3(0.),1.);}'}))
c.addPass(new UnrealBloomPass(new T.Vector2(innerWidth,innerHeight),num('bloom',.42),.55,.9));c.addPass(new OutputPass());if(q.has("raw"))r.render(scene,cam);else c.render()
window.done=true
