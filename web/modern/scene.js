import * as T from 'three'
import {EffectComposer} from 'three/addons/postprocessing/EffectComposer.js'
import {RenderPass} from 'three/addons/postprocessing/RenderPass.js'
import {UnrealBloomPass} from 'three/addons/postprocessing/UnrealBloomPass.js'
import {OutputPass} from 'three/addons/postprocessing/OutputPass.js'
import {createSkoll,studio} from './skoll.js'
const q=new URLSearchParams(location.search),num=(k,d)=>+(q.get(k)??d)
const r=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});r.setPixelRatio(2);r.setSize(innerWidth,innerHeight);document.body.append(r.domElement)
r.toneMapping=T.ACESFilmicToneMapping;r.toneMappingExposure=num('exp',1);r.shadowMap.enabled=true;r.shadowMap.type=T.PCFSoftShadowMap
const scene=new T.Scene();scene.environment=studio(r)
const cam=new T.PerspectiveCamera(num('fov',22),innerWidth/innerHeight,.1,60),a=num('yaw',24)*Math.PI/180,d=num('d',7.9),y=num('y',-.17)
cam.position.set(Math.sin(a)*d,y+num('up',-.35),Math.cos(a)*d);cam.lookAt(0,y,0)
const t0=performance.now(),it=createSkoll(num('h',.0048));console.log('built in',Math.round(performance.now()-t0),'ms');scene.add(it.group);it.set({jaw:num('jaw',0),power:num('p',1)})
const key=new T.DirectionalLight('#ffffff',1.1);key.position.set(-2.5,5,4);key.castShadow=true;key.shadow.mapSize.set(4096,4096);Object.assign(key.shadow.camera,{left:-1.6,right:1.6,top:1.6,bottom:-2.2,near:1,far:12});key.shadow.bias=-.0006;key.shadow.normalBias=.012;key.shadow.radius=5;scene.add(key)
const bg=new T.Mesh(new T.PlaneGeometry(2,2),new T.ShaderMaterial({depthTest:false,depthWrite:false,vertexShader:'varying vec2 u;void main(){u=uv;gl_Position=vec4(position.xy,1.,1.);}',
 fragmentShader:`varying vec2 u;void main(){float d=length((u-vec2(.52,.58))*vec2(1.,1.15));vec3 c=mix(vec3(.17,.185,.21),vec3(.012,.013,.017),smoothstep(.0,.78,d));c+=(fract(sin(dot(gl_FragCoord.xy,vec2(12.9,78.2)))*43758.5)-.5)*.004;gl_FragColor=vec4(c,1.);
 #include <tonemapping_fragment>
 #include <colorspace_fragment>
}`}));bg.frustumCulled=false;bg.renderOrder=-10;scene.add(bg)
const target=new T.WebGLRenderTarget(innerWidth*2,innerHeight*2,{type:T.HalfFloatType,samples:8}),c=new EffectComposer(r,target);c.setPixelRatio(2);c.setSize(innerWidth,innerHeight)
c.addPass(new RenderPass(scene,cam));c.addPass(new UnrealBloomPass(new T.Vector2(innerWidth,innerHeight),num('bloom',.17),.45,1.6));c.addPass(new OutputPass())
if(q.has('raw'))r.render(scene,cam);else c.render()
window.done=true
