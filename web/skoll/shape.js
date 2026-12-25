import {clamp,mix,ss,smin,smax,ell,cap,box,rot} from './sdf.js'
const {min,max,abs,hypot}=Math
// x is always positive here: the mesher mirrors it.
// Diamond-section blade from A to B: w wide, t thick, n its outward direction.
function blade(x,y,z,A,B,n,w0,w1,t0,t1){
  let d=[B[0]-A[0],B[1]-A[1],B[2]-A[2]];const L=hypot(...d);d=d.map(v=>v/L)
  const nd=n[0]*d[0]+n[1]*d[1]+n[2]*d[2];n=n.map((v,i)=>v-nd*d[i]);const nl=hypot(...n);n=n.map(v=>v/nl)
  const s=[d[1]*n[2]-d[2]*n[1],d[2]*n[0]-d[0]*n[2],d[0]*n[1]-d[1]*n[0]],p=[x-A[0],y-A[1],z-A[2]],dot=v=>p[0]*v[0]+p[1]*v[1]+p[2]*v[2]
  const a=dot(d),h=clamp(a/L),w=mix(w0,w1,h),t=mix(t0,t1,h)
  return smax((abs(dot(s))*t+abs(dot(n))*w-w*t)/hypot(w,t),max(-a,a-L),.02)}
const tri=t=>abs(t-Math.floor(t)-.5)*2
function cranium(x,y,z){return ell(x,y-.38,z+.12,.58,.66,.77)}
function headBase(x,y,z){
  let d=smin(cranium(x,y,z),ell(x,y+.26,z-.10,.42,.78,.52),.16)
  d=smin(d,cap(x,y,z,[.40,-.42,.06],[.13,-.90,.42],.085,.07),.08)
  d=smin(d,box(x,y+.90,z-.42,.12,.08,.09,.04),.09)
  d=smax(d,-ell(x-.46,y+.43,z-.44,.13,.27,.24),.06)
  return d}
function head(x,y,z){
  let d=headBase(x,y,z)
  d=smin(d,blade(x,y,z,[.60,.10,.12],[.17,-.34,.57],[.62,-.05,.78],.12,.055,.085,.07),.02)      // cheekbone blade
  d=smin(d,blade(x,y,z,[0,.16,.60],[0,-.27,.655],[0,0,1],.035,.085,.075,.075),.025)            // nose blade
  // Eye socket, slanted down towards the nose.
  const [u,v]=rot(x-.27,y-.03,.40);d=smax(d,-ell(u,v,z-.66,.21,.082,.22),.025)
  // Heavy brow plate hooding the eye.
  d=smin(d,blade(x,y,z,[-.03,.055,.69],[.62,.37,.27],[.45,-.35,.85],.07,.10,.09,.09),.02)
  const [a,b]=rot(x-.3,y-.27,.46);d=smin(d,box(a,b,z-.50+.55*max(0,x-.05)*max(.3,x),.33,.075,.13,.03),.03)
  return d}
const gap=(x,z)=>.010+.020*ss(.30,.42,z)*ss(.36,.26,x)
const split=(x,y,z)=>mix(-.585,-.17,ss(.50,-.02,z))+.058*(tri(x*7.6+.5)-.5)*2*ss(.30,.40,z)*ss(.36,.28,x)
export function mask(x,y,z){
  let d=head(x,y,z)
  const cr=cranium(x,y,z)
  // Crest running over the skull and two stepped side plates.
  const w=mix(.10,.045,ss(.5,1.05,y))
  d=min(d,smax(cr-.055,max(x-w,.36-y),.02))
  d=min(d,smax(cr-.026,max(abs(x-.30-.10*(y-.7))-.085,.46+.35*x-y,-.62-z),.02))
  // Hinge disc at the ear.
  const r=hypot(y-.02,z+.06);d=min(d,max(abs(x-.53)-.09,r-.17)-.012);d=smax(d,-max(abs(r-.115)-.015,.585-x),.014)
  d=smax(d,-max(r-.055,.57-x),.014)
  // Gaps between plates.
  const front=.02-z
  d=smax(d,-max(abs(y-.40-.42*x)-.0105,front-.1,x-.62,cr>.09?1:-1),.014)
  d=smax(d,-max(abs(x-.155-.30*(y+.27)*(y<-.27?-1:1.2))-.0105,y+.12,front+.25),.014)
  d=smax(d,-max(abs(y+.10+.9*(x-.44))-.0105,.36-x,front),.014)
  d=smax(d,-max(abs(z+.30+.25*y)-.0105,.1-y),.014)
  d=smax(d,-max(abs(z+.62+.1*y)-.0105,.0-y),.014)
  // Three vents at the temple.
  for(let i=0;i<3;i++){const [p,q]=rot(z-.10+.085*i,y-.25-.02*i,-.35);d=max(d,-box(p,q,x-.55,.016,.075,.12,.012))}
  const s=split(x,y,z);d=smax(d,s+gap(x,z)-y,.012)
  d=max(d,-ell(x,y+.52,z-.16,.235,.24,.40))
  return d}
export function jaw(x,y,z){
  let d=headBase(x,y,z)
  d=smin(d,blade(x,y,z,[0,-.74,.52],[0,-1.09,.60],[0,0,1],.17,.035,.09,.05),.03)
  d=smax(d,-max(abs(x-.135-.35*(y+.75)*(y>-.75?1:-.4))-.0105,.15-z,-y-1.2),.014)
  d=smax(d,-max(abs(y+.70-.45*(x-.13))-.0105,.14-x),.014)
  const s=split(x,y,z);d=smax(d,y-s+gap(x,z),.012)
  d=smax(d,-.10-z,.03)
  d=max(d,-ell(x,y+.52,z-.12,.235,.27,.42))
  d=max(d,-max(ell(x,y+.75,z+.12,.30,.6,.36)))                       // open underside for the neck
  return d}
// Dark structure seen through the gaps.
export function core(x,y,z){
  let d=headBase(x,y,z)+.05
  d=max(d,-.32+.0*z-y)
  d=max(d,-ell(x,y+.52,z-.20,.25,.27,.44))
  const [u,v]=rot(x-.27,y-.03,.40);d=smax(d,-ell(u,v,z-.62,.17,.05,.2),.02)
  return d}
const horn=[];{const P=[[.46,.50,-.05],[1.10,.52,-.12],[1.22,1.45,-.22],[.50,1.86,-.02]],n=26
  for(let i=0;i<=n;i++){const t=i/n,s=1-t,q=[0,1,2].map(k=>s*s*s*P[0][k]+3*s*s*t*P[1][k]+3*s*t*t*P[2][k]+t*t*t*P[3][k]);horn.push([...q,mix(.135,.006,t**.85)])}}
export const hornPath=horn
export function horns(x,y,z){
  let d=9,near=0,bestT=0;for(let i=0;i<horn.length-1;i++){const A=horn[i],B=horn[i+1],q=cap(x,y,z*1,A,B,A[3],B[3]);if(q<d){d=q;const dx=B[0]-A[0],dy=B[1]-A[1],dz=B[2]-A[2];bestT=(i+clamp(((x-A[0])*dx+(y-A[1])*dy+(z-A[2])*dz)/(dx*dx+dy*dy+dz*dz)))/(horn.length-1)}}
  // Overlapping scales along the horn, fading to a clean point.
  const k=bestT*13,f=k-Math.floor(k);d+=.020*f*(1-ss(.45,.8,bestT))
  d=smin(d,ell(x-.47,y-.50,z+.05,.13,.17,.19),.05)
  return d}
export const solid=(x,y,z)=>min(mask(x,y,z),jaw(x,y,z),core(x,y,z),horns(x,y,z))
