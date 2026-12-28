(()=>{const h=webkit.messageHandlers.ronin,say=(k,t)=>{try{h.postMessage([k,String(t).slice(0,400)])}catch(e){}},
words=v=>{try{return v instanceof Error?(v.name+': '+v.message):typeof v==='object'&&v?JSON.stringify(v):String(v)}catch(e){return String(v)}},
short=u=>{try{const x=new URL(u,location.href);return x.origin===location.origin?x.pathname+x.search:x.href}catch(e){return String(u)}};
addEventListener('error',e=>{const t=e.target;if(t&&t!==window&&t.tagName)say('File not loaded',t.tagName.toLowerCase()+' '+short(t.src||t.href||''));
  else say('JavaScript error',e.message+(e.filename?' ('+short(e.filename)+':'+e.lineno+')':''))},true);
addEventListener('unhandledrejection',e=>say('JavaScript error, not caught in a promise',words(e.reason)));
addEventListener('invalid',e=>{const t=e.target,l=t.labels&&t.labels[0];say('The browser held the form back',(l?l.innerText.trim():t.name||t.placeholder||t.id||t.type)+': '+t.validationMessage)},true);
const ce=console.error;console.error=function(...a){say('Console error',a.map(words).join(' '));return ce.apply(this,a)};
const f=window.fetch;if(f)window.fetch=function(i,o){const m=((o&&o.method)||(i&&i.method)||'GET').toUpperCase(),u=short(i&&i.url||i);say('+','');
  return f.apply(this,arguments).then(r=>{say('-','');if(!r.ok&&r.type!=='opaque')say('Failed request',m+' '+u+' answered '+r.status);return r},e=>{say('-','');if(!e||e.name!=='AbortError')say('Failed request',m+' '+u+': '+words(e));throw e})};
const X=XMLHttpRequest.prototype,o=X.open,s=X.send;X.open=function(m,u){this.__r=m+' '+short(u);return o.apply(this,arguments)};
X.send=function(){say('+','');let gone=false;this.addEventListener('abort',()=>gone=true);this.addEventListener('loadend',()=>{say('-','');if(!gone&&(this.status===0||this.status>=400))say('Failed request',this.__r+(this.status?' answered '+this.status:' got no answer'))});return s.apply(this,arguments)};
})()
