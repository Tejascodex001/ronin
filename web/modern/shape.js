import {clamp,mix,ss,smin,smax,ell,box} from './sdf.js'
const {min,max,abs,hypot,pow,sin}=Math
// x is always positive here: the mesher mirrors it.
const curve=pts=>y=>{let i=0;while(i<pts.length-2&&y>pts[i+1][0])i++
  const [a,b]=[pts[i],pts[i+1]],p=pts[i-1]??a,q=pts[i+2]??b,h=b[0]-a[0],t=clamp((y-a[0])/h),m0=(b[1]-p[1])/(b[0]-p[0])*h,m1=(q[1]-a[1])/(q[0]-a[0])*h,t2=t*t,t3=t2*t
  return a[1]*(2*t3-3*t2+1)+m0*(t3-2*t2+t)+b[1]*(3*t2-2*t3)+m1*(t3-t2)}
const W=curve([[-1.02,.17],[-.8,.285],[-.5,.435],[-.2,.52],[.1,.565],[.5,.56],[.8,.44]])
const F=curve([[-1.02,.56],[-.8,.60],[-.55,.60],[-.3,.62],[0,.645],[.25,.655],[.5,.60],[.8,.42]])
const B=curve([[-1.02,.02],[-.6,.10],[-.35,.26],[0,.56],[.4,.80],[.8,.60]])
export const brow=x=>.045+.40*x+.10*x*x
const cheek=x=>-.10+(x-.50)*1.15
function base(x,y,z){
  const w=W(y),D=z>0?F(y):B(y),n=z>0?2.15:2
  let d=(pow(pow(x/w,n)+pow(abs(z)/D,n),1/n)-1)*min(w,D)
  d=smax(d,max(-.985-y,y-.62),.10)
  return smin(d,ell(x,y-.40,z+.13,.585,.62,.77),.10)}
function face(x,y,z){
  let d=base(x,y,z);const f=ss(.02,.22,z)
  const b=y-brow(x);d+=f*.085*ss(.014,-.022,b)*ss(-.34,-.05,b)*ss(.60,.44,x)            // overhanging brow
  const c=y-cheek(x);d+=f*.042*ss(.02,-.05,c)*ss(-.46,-.08,c)*ss(.10,.20,x)             // hollow under the cheekbone
  const w=mix(.105,.045,ss(-.30,.05,y));d-=f*.052*(hypot(max(0,1-x/w),.12)-.12)*ss(-.345,-.29,y)*ss(.14,-.02,y) // nose edge
  return d}
const edge=(y,z)=>z-(.15+.52*pow(max(0,y-.12),1.25)-.16*max(0,-y-.1))                  // face plate against shell
export const split=(x,y,z)=>mix(-.575,-.15,ss(.44,.02,z))-.035*ss(.02,.21,x)*ss(.30,.42,z)
const G=.0075,K=.014
const eyeUV=(x,y)=>{const t=clamp((x-.105)/.335);return[t,y-brow(x)+.066-.012*t]}
const slit=(x,y,z,g)=>{const [t,v]=eyeUV(x,y);return max(abs(v)-(.010+.020*Math.sqrt(t)*ss(1.05,.75,t))-g,.105-g-x,x-.44-g,.1-z)}
const cup=(x,y,z)=>ell(x,y+.60,z-.10,.27,.30,.42)
export function mask(x,y,z){
  let d=face(x,y,z);d=smax(d,G-edge(y,z),K);d=smax(d,split(x,y,z)+.007-y,K)
  d=smax(d,-slit(x,y,z,.012),.012)
  d=smax(d,-max(abs(y-.40-.50*x)-G,.2-z),K)                                            // one line across the forehead
  return max(d,-cup(x,y,z),-(face(x,y,z)+.10))}
export function jaw(x,y,z){
  let d=face(x,y,z);d=smax(d,y-split(x,y,z)+.007,K);d=smax(d,-.10-z,.03)
  d=smax(d,-max(abs(x-.17-.22*(y+.98))-G,.15-z),K)
  return max(d,-cup(x,y,z),-ell(x,y+.85,z+.14,.30,.60,.42))}
const ear=(y,z)=>hypot(y-.03,z+.13)
export function shell(x,y,z){
  let d=base(x,y,z)-.012;d=smax(d,edge(y,z)+G,K);d=smax(d,split(x,y,z)+.007-y,K)
  d=smax(d,-max(abs(x-.20-.05*z)-G,.45-y),K)
  const r=ear(y,z);d=smax(d,.205-r,K)
  d=min(d,smax(max(abs(x-.50)-.115,r-.188),0-1,K))
  d=smax(d,-max(abs(r-.135)-.014,.590-x),.008)
  return smax(d,-.32-y-.4*z,.03)}
export const ring=(x,y,z)=>max(abs(ear(y,z)-.135)-.0115,abs(x-.592)-.010)
export function core(x,y,z){const d=face(x,y,z)+.040;return max(d,-cup(x,y,z),-.60-y,-.42-y-.5*z)}
export const eye=(x,y,z)=>max(abs(face(x,y,z)+.034)-.012,slit(x,y,z,-.003))
export function neck(x,y,z){
  const Y=y+.35,r=.285+.10*ss(-1.2,-1.75,y),q=hypot(x,(z+.17+.10*Y)*.94)-r
  let d=q-.0065*sin(y*88)*ss(-1.62,-1.5,y);return max(d*.75,y+.25,-1.75-y)}
export function collar(x,y,z){
  const a=hypot(x/1.12,(z+.30)/.72),top=-1.47-.34*pow(max(0,a-.30),1.2)
  let d=max(smax((y-top)*.85,(a-1)*.72,.22),-1.95-y);d=smax(d,(.42-a)*.8,.03)
  return smax(d,-max(abs(a-.60)-.010,-1.9-y),K)}
export const rod=(x,y,z)=>{const t=clamp((-.42-y)/1.1);return max(hypot(x-mix(.33,.40,t),z-mix(-.16,-.02,t))-.026-.012*ss(.55,.56,t),y+.36,-1.58-y)*.95}
export const solid=(x,y,z)=>min(mask(x,y,z),jaw(x,y,z),shell(x,y,z),core(x,y,z),neck(x,y,z),collar(x,y,z),rod(x,y,z))
