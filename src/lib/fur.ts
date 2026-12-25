/**
 * Soft fur in 3D. Each body part is drawn as a stack of thin shells; every shell shows only the
 * strands that reach its height, so together they read as plush. One hidden WebGL canvas is
 * shared by every companion on screen, and the result is copied into the visible one.
 */
export interface Part {
  /** Centre, in body radii. y points up, z towards the viewer. */
  at: [number, number, number];
  size: [number, number, number];
  /** Turn around z, then lean around x, in radians. */
  turn?: number;
  lean?: number;
  fur: number;
  /** 0 is honey, 1 is cream. */
  pale?: number;
}
export interface Coat {
  /** Body first; it carries the pale face and belly. */
  parts: Part[];
  yaw: number;
  pitch: number;
  roll: number;
  /** How far the fur is swept, by movement and by breath. */
  sway: [number, number, number];
  /** Pointer on the body, and how strongly it presses the fur. */
  touch: [number, number, number];
  /** Directions of the two eyes and the mouth on the body, where the fur is short. */
  marks: [number, number, number][];
}

const VS = `#version 300 es
layout(location=0) in vec3 p;
uniform vec3 at,size,sway,mark[3]; uniform vec4 rot; uniform vec3 head,touch; uniform float fur,shells,zoom,body;
out vec3 vp; out vec3 vn; out float vh,vl;
mat3 rx(float a){float s=sin(a),c=cos(a);return mat3(1,0,0,0,c,s,0,-s,c);}
mat3 ry(float a){float s=sin(a),c=cos(a);return mat3(c,0,-s,0,1,0,s,0,c);}
mat3 rz(float a){float s=sin(a),c=cos(a);return mat3(c,s,0,-s,c,0,0,0,1);}
void main(){
  float h=float(gl_InstanceID)/(shells-1.);
  vec3 q=p; float len=fur;
  if(body>.5){ q.xz*=1.-.13*p.y-.05*p.y*p.y; for(int i=0;i<3;i++) len*=mix(i==2?.5:.3,1.,smoothstep(.12,.42,distance(p,mark[i]))); }
  mat3 own=rz(rot.x)*rx(rot.y), all=rz(head.z)*rx(-head.y)*ry(head.x);
  vec3 n=normalize(all*own*(p/size)), w=all*(own*(q*size)+at);
  float press=touch.z*exp(-6.*dot(w.xy-touch.xy,w.xy-touch.xy))*step(0.,n.z);
  len*=1.-.55*press;
  vec3 bend=vec3(0.,-.42,.06)+sway+vec3((w.xy-touch.xy)*press*1.6,0.);
  w+=n*h*len+bend*h*h*len;
  vp=p; vn=n; vh=h; vl=len/max(fur,.001);
  gl_Position=vec4(w.xy*zoom,-w.z*.25,1.);
}`;
/** Works out the strands on one face of a cube map: how far the nearest root is, its random length and shade, and a soft mottling. */
const BAKE_VS = `#version 300 es
layout(location=0) in vec3 p; out vec2 uv; void main(){uv=p.xy;gl_Position=vec4(p.xy,0.,1.);}`;
const BAKE_FS = `#version 300 es
precision highp float;
in vec2 uv; uniform float dense; uniform vec3 fx,fy,fz; out vec4 o;
vec3 h3(vec3 p){p=fract(p*vec3(.1031,.103,.0973));p+=dot(p,p.yxz+33.33);return fract((p.xxy+p.yxx)*p.zyx);}
float soft(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);float r=0.;for(int k=0;k<8;k++){vec3 g=vec3(k&1,(k>>1)&1,(k>>2)&1);vec3 w=mix(1.-f,f,g);r+=w.x*w.y*w.z*h3(i+g).x;}return r;}
// Strand roots lie on a Fibonacci spiral, which covers a sphere evenly without seams or rows.
// This finds the root nearest to p out of n (Keinert et al., "Spherical Fibonacci Mapping").
const float TAU=6.2831853,PHI=1.6180340;
vec2 root(vec3 p,float n){
  float k=max(2.,floor(log(n*.5*TAU*sqrt(5.)*(1.-p.z*p.z))/log(PHI+1.))), fk=pow(PHI,k)/sqrt(5.);
  vec2 F=vec2(round(fk),round(fk*PHI)), a=2.*F/n, b=TAU*(fract((F+1.)*PHI)-(PHI-1.));
  mat2 m=mat2(a.y,-a.x,b.y,-b.x)/(a.y*b.x-a.x*b.y);
  vec2 c=floor(m*vec2(atan(p.y,p.x),p.z-1.+1./n)); float best=8.,id=0.;
  for(int s=0;s<4;s++){
    float i=clamp(dot(F,vec2(s&1,s>>1)+c),0.,n-1.), z=1.-(2.*i+1.)/n, r=sqrt(1.-z*z), w=TAU*fract(i*PHI);
    vec3 q=normalize(vec3(cos(w)*r,sin(w)*r,z)+(h3(vec3(i,7.,3.))-.5)*1.5/sqrt(n)); float d=dot(q-p,q-p);
    if(d<best){best=d;id=i;}
  }
  return vec2(id,sqrt(best));
}
void main(){
  vec3 d=normalize(fx*uv.x+fy*uv.y+fz); vec2 hit=root(d.yzx,2.*TAU*dense*dense); vec3 r=h3(vec3(hit.x,1.,5.));
  o=vec4(min(1.,hit.y*dense*.8),r.x,r.y,soft(d*4.));
}`;
const FS = `#version 300 es
precision highp float; precision mediump samplerCube;
in vec3 vp,vn; in float vh,vl; uniform float pale,body; uniform samplerCube strands; out vec4 o;
void main(){
  vec4 hit=texture(strands,normalize(vp)); vec3 r=vec3(hit.g,hit.b,fract(hit.g*7.+hit.b*3.));
  float len=.55+.45*r.x, a=1.;
  if(vh>.001){ float t=vh/len; if(t>1.) discard; a=smoothstep(1.,.35,hit.r/(.576*(1.-t*t*.8))); if(a<.03) discard; }
  float cream=pale;
  if(body>.5){ vec3 d=vp-normalize(vec3(0.,-.34,1.)); cream=smoothstep(.82,.42,length(d*vec3(.92,1.02,1.))); }
  vec3 honey=mix(vec3(.96,.66,.16),vec3(1.,.84,.38),vh), milk=mix(vec3(.98,.86,.66),vec3(1.,.96,.87),vh);
  vec3 c=mix(honey,milk,cream);
  c*=.95+.10*r.y; c*=.95+.10*hit.a;
  vec3 N=normalize(vn+(r-.5)*.22), L=normalize(vec3(-.45,.8,.62));
  float lit=dot(N,L)*.5+.5, deep=mix(.76,1.,smoothstep(0.,.7,vh/max(vl,.35)));
  c*=mix(vec3(.70,.55,.50),vec3(1.12,1.10,1.06),smoothstep(.12,.95,lit))*deep;
  float rim=pow(1.-max(vn.z,0.),2.6)*vh; c+=vec3(1.,.86,.60)*rim*.34*smoothstep(-.3,.8,vn.y);
  o=vec4(min(c,1.)*a,a);
}`;

type GL = WebGL2RenderingContext;
type Mesh = { vao: WebGLVertexArrayObject; count: number };
interface Kit {
  gl: GL; el: HTMLCanvasElement; prog: WebGLProgram; at: Record<string, WebGLUniformLocation | null>;
  /** A finer ball for the body, a coarser one for ears, arms and feet. */
  ball: [Mesh, Mesh];
  strands: (dense: number) => WebGLTexture;
  /** WebGL drawn by the processor, as on a computer without a working graphics driver. */
  soft: boolean;
}
let kit: Kit | null | undefined;

function program(gl: GL, vs: string, fs: string): WebGLProgram | null {
  const prog = gl.createProgram()!;
  for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]] as const) {
    const s = gl.createShader(type)!;
    gl.shaderSource(s, src);
    gl.compileShader(s);
    gl.attachShader(prog, s);
  }
  gl.linkProgram(prog);
  if (gl.getProgramParameter(prog, gl.LINK_STATUS)) return prog;
  console.warn("fur", gl.getProgramInfoLog(prog));
  return null;
}
function mesh(gl: GL, v: number[], ix: number[]): Mesh {
  const vao = gl.createVertexArray()!;
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(ix), gl.STATIC_DRAW);
  return { vao, count: ix.length };
}
function ball(gl: GL, cols: number, rows: number): Mesh {
  const v: number[] = [], ix: number[] = [];
  for (let y = 0; y <= rows; y++) for (let x = 0; x <= cols; x++) {
    const a = (y / rows) * Math.PI, b = (x / cols) * Math.PI * 2;
    v.push(Math.sin(a) * Math.sin(b), Math.cos(a), Math.sin(a) * Math.cos(b));
    if (x < cols && y < rows) { const i = y * (cols + 1) + x; ix.push(i, i + cols + 1, i + 1, i + 1, i + cols + 1, i + cols + 2); }
  }
  return mesh(gl, v, ix);
}

function build(): Kit | null {
  const el = document.createElement("canvas");
  el.width = el.height = 1;
  const gl = el.getContext("webgl2", { alpha: true, antialias: false, premultipliedAlpha: true, powerPreference: "low-power" });
  if (!gl) return null;
  const prog = program(gl, VS, FS), bake = program(gl, BAKE_VS, BAKE_FS);
  if (!prog || !bake) return null;
  const quad = mesh(gl, [-1, -1, 0, 3, -1, 0, -1, 3, 0], [0, 1, 2]);
  gl.depthFunc(gl.LEQUAL);
  gl.enable(gl.CULL_FACE);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  const FACES = [[0, 0, -1, 0, -1, 0, 1, 0, 0], [0, 0, 1, 0, -1, 0, -1, 0, 0], [1, 0, 0, 0, 0, 1, 0, 1, 0], [1, 0, 0, 0, 0, -1, 0, -1, 0], [1, 0, 0, 0, -1, 0, 0, 0, 1], [-1, 0, 0, 0, -1, 0, 0, 0, -1]];
  const made = new Map<number, WebGLTexture>();
  const strands = (dense: number) => {
    const old = made.get(dense);
    if (old) return old;
    const t = gl.createTexture()!, size = dense > 20 ? 512 : dense > 10 ? 256 : 128, fb = gl.createFramebuffer();
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, t);
    gl.texStorage2D(gl.TEXTURE_CUBE_MAP, 1, gl.RGBA8, size, size);
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_CUBE_MAP, k, gl.LINEAR);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.useProgram(bake);
    gl.bindVertexArray(quad.vao);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.viewport(0, 0, size, size);
    gl.uniform1f(gl.getUniformLocation(bake, "dense"), dense);
    FACES.forEach((f, i) => {
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_CUBE_MAP_POSITIVE_X + i, t, 0);
      ["fx", "fy", "fz"].forEach((n, k) => gl.uniform3fv(gl.getUniformLocation(bake, n), f.slice(k * 3, k * 3 + 3)));
      gl.drawElements(gl.TRIANGLES, 3, gl.UNSIGNED_SHORT, 0);
    });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(fb);
    made.set(dense, t);
    return t;
  };
  const at: Kit["at"] = {};
  for (const n of ["at", "size", "sway", "mark", "rot", "head", "touch", "fur", "shells", "zoom", "body", "pale"]) at[n] = gl.getUniformLocation(prog, n);
  // The driver may take the context away, for example after sleep; the next frame builds a new one.
  el.addEventListener("webglcontextlost", (e) => { e.preventDefault(); kit = undefined; }, { once: true });
  const info = gl.getExtension("WEBGL_debug_renderer_info");
  const soft = /swiftshader|basic render|llvmpipe|software/i.test(String(info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : ""));
  return { gl, el, prog, at, ball: [ball(gl, 32, 22), ball(gl, 18, 12)], strands, soft };
}
/** True when the fur is drawn without a graphics card, which calls for the lighter version from the start. */
export const furIsCostly = () => !!kit?.soft;

/** Draws the coat into a square of `px` pixels, or returns null where WebGL is missing. `quality` from 0 to 1 sets how many layers it has. */
export function drawFur(c: Coat, px: number, zoom: number, quality = 1): HTMLCanvasElement | null {
  if (kit === undefined) kit = build();
  if (!kit) return null;
  const { gl, el, at, ball: [fine, coarse], strands, prog } = kit;
  // Density follows a few fixed steps, so a changed size reuses the strands that were worked out.
  const thick = px < 180 ? 20 : px < 320 ? 28 : 34;
  const hair = c.parts.map((p) => strands(Math.max(5, Math.round(Math.max(...p.size) * thick))));
  // Grow only, so two companions of different size do not fight over it.
  if (el.width < px) el.width = el.height = px;
  gl.useProgram(prog);
  gl.enable(gl.DEPTH_TEST);
  gl.enable(gl.BLEND);
  gl.viewport(0, el.height - px, px, px);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  const shells = Math.round((px < 160 ? 16 : px < 300 ? 22 : 28) * (0.4 + 0.6 * quality));
  gl.uniform1f(at.zoom!, zoom);
  gl.uniform3fv(at.sway!, c.sway);
  gl.uniform3fv(at.touch!, c.touch);
  gl.uniform3fv(at.mark!, c.marks.flat());
  gl.uniform3f(at.head!, c.yaw, c.pitch, c.roll);
  const deep = (p: Part) => p.at[2] * Math.cos(c.yaw) - p.at[0] * Math.sin(c.yaw);
  for (const i of c.parts.map((_, i) => i).sort((a, b) => deep(c.parts[a]!) - deep(c.parts[b]!))) {
    const p = c.parts[i]!, m = i ? coarse : fine, layers = i ? Math.ceil(shells * 0.7) : shells;
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, hair[i]!);
    gl.bindVertexArray(m.vao);
    gl.uniform1f(at.shells!, layers);
    gl.uniform3fv(at.at!, p.at);
    gl.uniform3fv(at.size!, p.size);
    gl.uniform4f(at.rot!, p.turn ?? 0, p.lean ?? 0, 0, 0);
    gl.uniform1f(at.fur!, p.fur);
    gl.uniform1f(at.body!, i ? 0 : 1);
    gl.uniform1f(at.pale!, p.pale ?? 0);
    gl.drawElementsInstanced(gl.TRIANGLES, m.count, gl.UNSIGNED_SHORT, 0, layers);
  }
  return el;
}
