import * as T from 'three'
import { galley } from './galley.js'

function sea(reflection) {
  const material = new T.ShaderMaterial({
    uniforms: { time: { value: 0 }, reflection: { value: reflection } },
    vertexShader: `
      uniform float time;
      varying vec3 point;
      varying vec2 screen;
      void main(){
        vec3 p=position;
        float x=p.x, z=p.z;
        p.y+=.075*sin(.92*x+.68*z-1.8*time)+.055*sin(2.2*z-.55*x+1.4*time)+.043*sin(3.1*z+.9*x-.96*time);
        point=p;
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
        screen=gl_Position.xy*.5+.5;
      }`,
    fragmentShader: `
      uniform float time;
      uniform sampler2D reflection;
      varying vec3 point;
      varying vec2 screen;
      float noise(vec2 p){return fract(sin(dot(p,vec2(93.7,141.1)))*4375.348);}
      void main(){
        float z=point.z,x=point.x;
        vec3 normal=normalize(cross(dFdx(point),dFdy(point)));
        float d=clamp((z+4.)/16.,0.,1.);
        vec3 water=mix(vec3(.59,.829,.782),vec3(.08,.51,.509),smoothstep(0.,.48,d));
        water=mix(water,vec3(.026,.128,.19),smoothstep(.3,1.,d));
        float glint=sin(x*1.42+19.*z+time*1.84+3.*sin(x*.67+3.*z))+sin(x*.86-37.*z+time*1.31);
        float slope=normal.z+.3*normal.x;
        water+=(floor(11.*slope)*.021+.018*glint)*(1.-d);
        float strip=1.-smoothstep(.1,3.9,abs(x+3.25+.24*glint));
        water=mix(water,vec3(1.,.861,.586),strip*(.15+smoothstep(.27,1.44,glint))*(1.-d));
        vec4 refl=texture2D(reflection,screen+vec2(.007*glint+.04*normal.x,.013*glint+.02*slope));
        water=mix(water,vec3(.021,.154,.19)+.6*refl.rgb,refl.a*.78*(1.-smoothstep(.15,.95,d)));
        float wake=abs(z-.44*x-1.18-.23*sin(x*2.+time*1.5)+.16*glint);
        float foam=(1.-smoothstep(.14,.69,wake))*(1.-smoothstep(4.,6.9,abs(x)))*smoothstep(-.75,.63,glint);
        water=mix(water,vec3(.94,1.,.945),clamp(foam+.52*smoothstep(1.45,1.82,glint)*smoothstep(-.14,.14,slope)*(1.-d),0.,1.));
        water=mix(water,vec3(.02745,.12549,.18039),smoothstep(.69,1.,d));
        gl_FragColor=vec4(water+.023*(noise(gl_FragCoord.xy)-.5),1.);
      }`,
  })
  const geometry = new T.PlaneGeometry(36, 24, 136, 144)
  geometry.rotateX(-Math.PI / 2)
  geometry.translate(-9, 0, 8)
  const ocean = new T.Mesh(geometry, material)
  ocean.frustumCulled = false
  return ocean
}

export function launch(canvas, toggle) {
  const renderer = new T.WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: 'low-power' })
  const scene = new T.Scene()
  const camera = new T.OrthographicCamera(-1150 / 55, 450 / 55, 570 / 55, -180 / 55, 0.1, 160)
  camera.position.set(0, 9, 42)
  camera.lookAt(0, 0, 0)
  const reflection = new T.WebGLRenderTarget(800, 375)
  const { ship, update } = galley()
  const light = new T.DirectionalLight(0xffebcf, 2.5)
  light.position.set(-6, 11, 6)
  const rim = new T.DirectionalLight(0xffcb7b, 1.9)
  rim.position.set(-5, 4, -4)
  const ocean = sea(reflection.texture)
  scene.add(new T.HemisphereLight(0xe5fcff, 0x78a6a5, 1.65), light, rim, ship, ocean)
  let spin = 0,
    angle = 0,
    t = 0,
    last = 0,
    raf = 0,
    inside = true
  const reduce = matchMedia('(prefers-reduced-motion: reduce)')
  let paused = reduce.matches
  function draw() {
    update(t, angle + 0.035 * Math.sin(t * 0.56))
    ocean.material.uniforms.time.value = t
    // Mirror the rig and hull in the water plane before the wave shader refracts it.
    ocean.visible = false
    ship.scale.y = -1
    ship.position.y *= -1
    renderer.setRenderTarget(reflection)
    renderer.render(scene, camera)
    ship.scale.y = 1
    ship.position.y *= -1
    renderer.setRenderTarget(null)
    ocean.visible = true
    renderer.render(scene, camera)
  }
  function frame(now) {
    if (now - last >= 32) {
      t += Math.min(0.06, (now - last) / 1000)
      last = now
      angle += (spin - angle) * 0.054
      draw()
    }
    raf = requestAnimationFrame(frame)
  }
  function sync() {
    cancelAnimationFrame(raf)
    if (!paused && inside && !document.hidden) raf = requestAnimationFrame(frame)
    toggle.setAttribute('aria-label', paused ? 'Play animation' : 'Pause animation')
    toggle.title = toggle.getAttribute('aria-label')
    toggle.classList.toggle('stopped', paused)
  }
  const resize = () => {
    const w = Math.max(800, Math.min(2400, Math.ceil((canvas.clientWidth * devicePixelRatio) / 32) * 32))
    renderer.setSize(w, Math.round((w * 750) / 1600), false)
    draw()
  }
  resize()
  canvas.classList.add('rendering')
  canvas.addEventListener('webglcontextlost', () => {
    paused = true
    sync()
    canvas.classList.remove('rendering')
    toggle.hidden = true
  })
  new ResizeObserver(resize).observe(canvas)
  new IntersectionObserver(([entry]) => {
    inside = entry.isIntersecting
    sync()
  }).observe(canvas)
  document.addEventListener('visibilitychange', sync)
  reduce.addEventListener('change', () => {
    paused = reduce.matches
    sync()
  })
  canvas.addEventListener('pointermove', (e) => {
    const rect = canvas.getBoundingClientRect()
    spin = Math.max(-0.23, Math.min(0.2, ((e.clientX - rect.left) / rect.width - 0.72) * 0.7))
  })
  canvas.addEventListener('pointerleave', () => {
    spin = 0
  })
  toggle.onclick = () => {
    paused = !paused
    sync()
  }
  toggle.hidden = false
  sync()
}
