// Distance-field building blocks and a surface-nets mesher for a left/right symmetric shape.
const {min,max,abs,sqrt,hypot,floor,cos,sin}=Math
export const clamp=(x,a=0,b=1)=>min(b,max(a,x)),mix=(a,b,t)=>a+(b-a)*t,ss=(a,b,x)=>{x=clamp((x-a)/(b-a));return x*x*(3-2*x)}
export const smin=(a,b,k)=>{const h=max(k-abs(a-b),0)/k;return min(a,b)-h*h*k*.25},smax=(a,b,k)=>-smin(-a,-b,k)
export const ell=(x,y,z,a,b,c)=>{const p=hypot(x/a,y/b,z/c),q=hypot(x/a/a,y/b/b,z/c/c);return q<1e-9?-min(a,b,c):p*(p-1)/q}
export const cap=(x,y,z,A,B,r0,r1=r0)=>{const bx=B[0]-A[0],by=B[1]-A[1],bz=B[2]-A[2],px=x-A[0],py=y-A[1],pz=z-A[2]
  const h=clamp((px*bx+py*by+pz*bz)/(bx*bx+by*by+bz*bz));return hypot(px-bx*h,py-by*h,pz-bz*h)-mix(r0,r1,h)}
export const box=(x,y,z,a,b,c,r=0)=>{const X=abs(x)-a+r,Y=abs(y)-b+r,Z=abs(z)-c+r;return hypot(max(X,0),max(Y,0),max(Z,0))+min(max(X,Y,Z),0)-r}
export const rot=(u,v,a)=>[u*cos(a)+v*sin(a),-u*sin(a)+v*cos(a)]

export function mesh(f,lo,hi,h,scene=f){
  const nx=Math.ceil(hi[0]/h)+2,ny=Math.ceil((hi[1]-lo[1])/h)+1,nz=Math.ceil((hi[2]-lo[2])/h)+1,B=8
  const X=i=>(i-.5)*h,Y=j=>lo[1]+j*h,Z=k=>lo[2]+k*h,at=(i,j,k)=>i+nx*(j+ny*k),d=new Float32Array(nx*ny*nz).fill(1)
  const F=(x,y,z)=>f(abs(x),y,z)
  for(let k=0;k<nz;k+=B)for(let j=0;j<ny;j+=B)for(let i=0;i<nx;i+=B){
    const c=F(X(i+B/2),Y(j+B/2),Z(k+B/2)),R=h*B*1.9
    const far=abs(c)>R
    for(let c2=k;c2<min(nz,k+B);c2++)for(let b=j;b<min(ny,j+B);b++)for(let a=i;a<min(nx,i+B);a++)d[at(a,b,c2)]=far?c:F(X(a),Y(b),Z(c2))}
  const id=new Int32Array(d.length).fill(-1),P=[],I=[]
  const E=[[0,1],[2,3],[4,5],[6,7],[0,2],[1,3],[4,6],[5,7],[0,4],[1,5],[2,6],[3,7]]
  for(let k=0;k<nz-1;k++)for(let j=0;j<ny-1;j++)for(let i=0;i<nx-1;i++){
    let m=0;const v=[];for(let c=0;c<8;c++){const q=d[at(i+(c&1),j+(c>>1&1),k+(c>>2))];v.push(q);if(q<0)m|=1<<c}
    if(!m||m===255)continue
    let n=0,x=0,y=0,z=0;for(const [a,b] of E)if((v[a]<0)!==(v[b]<0)){const t=v[a]/(v[a]-v[b]);n++
      x+=mix(a&1,b&1,t);y+=mix(a>>1&1,b>>1&1,t);z+=mix(a>>2,b>>2,t)}
    id[at(i,j,k)]=P.length/3;P.push(X(i+x/n),Y(j+y/n),Z(k+z/n))}
  const quad=(a,b,c,e,flip)=>{if(min(a,b,c,e)<0)return;flip?I.push(a,c,b,b,c,e):I.push(a,b,c,c,b,e)}
  for(let k=1;k<nz-1;k++)for(let j=1;j<ny-1;j++)for(let i=0;i<nx-1;i++){const s=d[at(i,j,k)]<0
    if(s!==(d[at(i+1,j,k)]<0))quad(id[at(i,j-1,k-1)],id[at(i,j,k-1)],id[at(i,j-1,k)],id[at(i,j,k)],!s)
    if(i&&s!==(d[at(i,j+1,k)]<0))quad(id[at(i-1,j,k-1)],id[at(i-1,j,k)],id[at(i,j,k-1)],id[at(i,j,k)],!s)
    if(i&&s!==(d[at(i,j,k+1)]<0))quad(id[at(i-1,j-1,k)],id[at(i,j-1,k)],id[at(i-1,j,k)],id[at(i,j,k)],!s)}
  const n=P.length/3,pos=new Float32Array(n*6),nor=new Float32Array(n*6),info=new Float32Array(n*4)
  const S=(x,y,z)=>scene(abs(x),y,z),e=h*.35
  const grad=(x,y,z)=>{const a=F(x+e,y,z)-F(x-e,y,z),b=F(x,y+e,z)-F(x,y-e,z),c=F(x,y,z+e)-F(x,y,z-e),l=hypot(a,b,c)||1;return[a/l,b/l,c/l]}
  for(let i=0;i<n;i++){let [x,y,z]=[P[3*i],P[3*i+1],P[3*i+2]],g
    for(let s=0;s<2;s++){g=grad(x,y,z);const q=clamp(F(x,y,z),-h*.5,h*.5);if(x>1e-5)x=max(0,x-g[0]*q);y-=g[1]*q;z-=g[2]*q}
    g=grad(x,y,z);let ao=0,w=1;for(let s=1;s<=5;s++){const r=.022*s*s*.55+.01;ao+=w*max(0,r-S(x+g[0]*r,y+g[1]*r,z+g[2]*r))/r;w*=.75}
    const c=.016,cur=(F(x+c,y,z)+F(x-c,y,z)+F(x,y+c,z)+F(x,y-c,z)+F(x,y,z+c)+F(x,y,z-c)-6*F(x,y,z))/c
    for(const m of [0,n]){const s=m?-1:1,o=3*(i+m);pos[o]=s*x;pos[o+1]=y;pos[o+2]=z;nor[o]=s*g[0];nor[o+1]=g[1];nor[o+2]=g[2];info[2*(i+m)]=clamp(1-ao/2.6);info[2*(i+m)+1]=cur}}
  const idx=new Uint32Array(I.length*2);for(let i=0;i<I.length;i+=3){idx.set([I[i],I[i+1],I[i+2]],i);idx.set([I[i]+n,I[i+2]+n,I[i+1]+n],I.length+i)}
  return{pos,nor,info,idx}
}
