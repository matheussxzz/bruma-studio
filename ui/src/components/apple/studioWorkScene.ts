import * as T from "three";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";

export const loopDuration = 8;
const TAU = Math.PI * 2;
const up = new T.Vector3(0, 1, 0);
const ease = (x: number) => x * x * (3 - 2 * x);

type Pose = readonly [time: number, x: number, y: number, z: number, roll?: number];

function handPose(poses: readonly Pose[], time: number, hand: T.Group) {
  let i = 1;
  while (i < poses.length - 1 && time > poses[i][0]) i++;
  const from = poses[i - 1];
  const to = poses[i];
  const w = ease(T.MathUtils.clamp((time - from[0]) / (to[0] - from[0]), 0, 1));
  hand.position.set(
    T.MathUtils.lerp(from[1], to[1], w),
    T.MathUtils.lerp(from[2], to[2], w),
    T.MathUtils.lerp(from[3], to[3], w),
  );
  hand.rotation.set(-0.15, 0, T.MathUtils.lerp(from[4] ?? 0, to[4] ?? 0, w));
}

function gesture(t: number, start: number, hold: number, end: number) {
  const attack = T.MathUtils.clamp((t - start) / (hold - start), 0, 1);
  const release = T.MathUtils.clamp((end - t) / (end - hold), 0, 1);
  return ease(Math.min(attack, release));
}

export function createStudioWorkScene(host: HTMLElement, onContextLoss?: () => void) {
  const renderer = new T.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
  renderer.setClearColor(0x07131e, 0);
  renderer.outputColorSpace = T.SRGBColorSpace;
  renderer.toneMapping = T.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.28;
  renderer.domElement.setAttribute("aria-hidden", "true");

  const scene = new T.Scene();
  const camera = new T.OrthographicCamera(-4, 4, 2, -2, 0.1, 35);
  const look = new T.Vector3(0, 1.31, 0.1);
  const cameraPos = new T.Vector3(6.35, 4.45, 10.2);
  scene.add(new T.HemisphereLight(0xb0edff, 0x20243a, 2.6));
  function light(color: number, energy: number, x: number, y: number, z: number) {
    const lamp = new T.DirectionalLight(color, energy);
    lamp.position.set(x, y, z);
    scene.add(lamp);
  }
  light(0xf6fbff, 4.0, -3, 7, 5);
  light(0x35cef8, 3.4, -5, 2.8, -4);
  light(0xffa989, 2.2, 5, 4, -2);

  const geometries = new Set<T.BufferGeometry>();
  const materials = new Set<T.Material>();
  function material(color: number, metalness = .22, roughness = .38) {
    const mat = new T.MeshStandardMaterial({ color, metalness, roughness });
    materials.add(mat);
    return mat;
  }
  function glow(color: number) {
    const mat = new T.MeshBasicMaterial({ color, toneMapped: false });
    materials.add(mat);
    return mat;
  }
  function draw(parent: T.Object3D, geo: T.BufferGeometry, mat: T.Material, x = 0, y = 0, z = 0) {
    geometries.add(geo);
    const mesh = new T.Mesh(geo, mat);
    mesh.position.set(x, y, z);
    parent.add(mesh);
    return mesh;
  }
  function box(parent: T.Object3D, mat: T.Material, size: [number, number, number],
    pos: [number, number, number], radius = .05) {
    return draw(parent, new RoundedBoxGeometry(...size, 2, radius), mat, ...pos);
  }
  const ink = material(0x151d32, .36);
  const dark = material(0x243a50, .54, .35);
  const trim = material(0x5b839c, .68, .3);
  const shell = material(0xe4eff6, .25, .3);
  const joint = material(0x203650, .53, .37);
  const accent = material(0x198bb8, .45, .3);
  const coral = material(0xff8066, .28, .34);
  const screen = material(0x06121e, .27, .31);
  const cyan = glow(0x70efff);
  const pale = glow(0xcafcff);
  const ember = glow(0xffb68a);
  const dim = glow(0x224756);

  // A soft contact shadow consists of one transparent plane, with no shadow map or texture.
  const shadow = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    uniforms: {},
    vertexShader: "varying vec2 p; void main(){p=uv;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.0);}",
    fragmentShader: "varying vec2 p; void main(){float d=length((p-.5)*2.0);gl_FragColor=vec4(.005,.013,.025,(1.0-smoothstep(.14,1.0,d))*.68);}",
  });
  materials.add(shadow);
  const ground = draw(scene, new T.PlaneGeometry(8.7, 5.2), shadow, 0, -.03, .16);
  ground.rotation.x = -Math.PI / 2;
  box(scene, ink, [6.25, .24, 3.32], [0, .13, .06], .21);
  box(scene, trim, [6.14, .075, 3.24], [0, .235, .06], .16);
  box(scene, dark, [6.02, .08, 3.11], [0, .287, .06], .14);
  box(scene, cyan, [2.94, .025, .023], [-.63, .17, 1.719], .01);
  box(scene, ember, [.39, .025, .023], [2.2, .17, 1.719], .01);
  for (const x of [-2.6, 2.6]) {
    box(scene, ink, [.58, .10, .52], [x, .05, 1.13], .10);
    box(scene, trim, [.18, .038, .12], [x, .34, -1.12], .023);
  }

  const consoleX = -.15;
  box(scene, ink, [4.18, .57, 1.65], [consoleX, .67, .73], .16);
  box(scene, dark, [4.31, .19, 1.69], [consoleX, .976, .73], .12);
  box(scene, trim, [3.99, .04, .035], [consoleX, .817, 1.554], .014);
  box(scene, ink, [3.94, .045, 1.34], [consoleX, 1.08, .75], .10);
  box(scene, accent, [.23, .052, .036], [-1.89, .67, 1.56], .015);
  box(scene, cyan, [.10, .02, .035], [-1.91, .67, 1.586], .007);
  for (const x of [-1.48, -1.10, -.72, -.34]) {
    box(scene, trim, [.032, .013, .72], [x, 1.11, .78], .009);
    for (let i = 0; i < 5; i++) {
      box(scene, dim, [.052, .012, .013], [x + .084, 1.111, .52 + i * .13], .006);
    }
  }
  const faderX = [-1.48, -1.10, -.72, -.34];
  const faders = faderX.map((x, i) => {
    const slider = new T.Group();
    slider.position.set(x, 1.157, .76);
    scene.add(slider);
    box(slider, i === 0 ? coral : shell, [.24, .096, .29], [0, 0, 0], .041);
    box(slider, i === 0 ? ember : cyan, [.135, .009, .04], [0, .05, 0], .012);
    return slider;
  });

  const knobGeo = new T.CylinderGeometry(.132, .15, .11, 20);
  const dial = new T.Group();
  dial.position.set(.56, 1.19, .54);
  scene.add(dial);
  draw(dial, knobGeo, trim);
  box(dial, pale, [.026, .014, .14], [0, .059, .038], .008);
  for (const [x, z] of [[.99, .53], [1.35, .53], [1.34, .92]]) {
    draw(scene, knobGeo, dark, x, 1.16, z).scale.setScalar(.68);
    box(scene, cyan, [.024, .012, .075], [x, 1.201, z + .02], .008);
  }
  const buttons = [.29, .63, .97, 1.31].map((x, i) => {
    const mat = glow(i === 2 ? 0x6be8ff : 0x274357);
    const pad = box(scene, mat, [.24, .04, .21], [x, 1.138, 1.23], .041);
    box(scene, trim, [.278, .02, .247], [x, 1.12, 1.23], .042);
    return { pad, mat };
  });

  // Monitor, spectral display and a position marker over the waveform.
  const display = new T.Group();
  display.position.set(1.35, 1.99, -.80);
  display.rotation.set(-.07, .19, 0);
  scene.add(display);
  box(scene, ink, [.86, .12, .50], [1.37, .36, -.86], .09);
  box(scene, trim, [.20, 1.19, .20], [1.37, 1.04, -.87], .065);
  box(display, trim, [2.26, 1.46, .24], [0, 0, 0], .125);
  box(display, ink, [2.16, 1.35, .24], [0, .018, .05], .108);
  box(display, screen, [1.96, 1.12, .087], [0, .09, .177], .071);
  for (let i = 0; i < 7; i++) {
    box(display, dim, [.010, .79, .006], [-.85 + i * .285, .12, .235], .004);
  }
  for (const y of [-.27, -.005, .26, .50]) {
    box(display, dim, [1.75, .008, .006], [0, y, .235], .004);
  }
  const waveData = new Float32Array(66 * 3);
  const waveGeo = new T.BufferGeometry();
  const waveAttr = new T.BufferAttribute(waveData, 3).setUsage(T.DynamicDrawUsage);
  waveGeo.setAttribute("position", waveAttr);
  waveGeo.boundingSphere = new T.Sphere(new T.Vector3(0, .23, .25), 1.2);
  geometries.add(waveGeo);
  const waveMaterial = new T.LineBasicMaterial({ color: 0x78f5ff, toneMapped: false });
  materials.add(waveMaterial);
  display.add(new T.Line(waveGeo, waveMaterial));
  const marker = box(display, ember, [.035, .67, .016], [0, .14, .27], .01);
  const meters: T.Mesh[] = [];
  for (let i = 0; i < 13; i++) {
    meters.push(box(display, i === 10 || i === 12 ? ember : cyan,
      [.075, 1, .018], [-.78 + i * .13, -.2, .265], .011));
  }
  box(display, cyan, [.20, .035, .027], [.75, -.56, .185], .012);
  box(display, trim, [.51, .036, .023], [-.49, -.56, .184], .011);

  const speaker = new T.Group();
  speaker.position.set(2.45, .83, .17);
  speaker.rotation.y = -.25;
  scene.add(speaker);
  box(speaker, ink, [.72, .91, .62], [0, 0, 0], .105);
  box(speaker, dark, [.65, .83, .12], [0, 0, .29], .077);
  const faceGeo = new T.CylinderGeometry(1, 1, .1, 24).rotateX(Math.PI / 2);
  for (const [y, radius] of [[-.14, .22], [.225, .11]]) {
    draw(speaker, faceGeo, trim, 0, y, .35).scale.set(radius, radius, .34);
    draw(speaker, faceGeo, ink, 0, y, .373).scale.set(radius * .83, radius * .83, .22);
    draw(speaker, faceGeo, dark, 0, y, .392).scale.set(radius * .44, radius * .44, .20);
  }
  box(speaker, cyan, [.12, .025, .02], [0, -.37, .366], .009);

  const body = new T.Group();
  body.position.set(-1.12, 1.68, -.61);
  scene.add(body);
  box(scene, ink, [.83, .52, .79], [-1.12, .57, -.68], .19);
  box(body, shell, [1.18, .84, .73], [0, -.24, 0], .27);
  box(body, dark, [.42, .31, .078], [0, -.35, .36], .086);
  box(body, cyan, [.19, .032, .018], [0, -.34, .406], .012);
  draw(body, new T.CylinderGeometry(.23, .25, .29, 20), joint, 0, .22, 0);
  const head = new T.Group();
  head.position.set(0, .71, .035);
  body.add(head);
  box(head, shell, [1.45, 1.17, 1.08], [0, 0, 0], .284);
  box(head, trim, [1.30, .92, .168], [0, -.014, .47], .19);
  box(head, screen, [1.18, .82, .17], [0, -.01, .53], .177);
  const leftEye = box(head, cyan, [.20, .31, .051], [-.245, .083, .624], .079);
  const rightEye = box(head, cyan, [.20, .31, .051], [.249, .083, .624], .079);
  const smileGeo = new T.TubeGeometry(new T.QuadraticBezierCurve3(
    new T.Vector3(-.12, -.147, .626), new T.Vector3(0, -.244, .649), new T.Vector3(.13, -.148, .626)),
  13, .022, 6, false);
  draw(head, smileGeo, pale);
  const earGeo = new T.CylinderGeometry(.30, .30, .21, 24).rotateZ(Math.PI / 2);
  for (const side of [-1, 1]) {
    draw(head, earGeo, ink, side * .766, .018, -.06);
    draw(head, earGeo, accent, side * .865, .018, -.06).scale.set(.43, .83, .83);
    draw(head, earGeo, cyan, side * .923, .018, -.06).scale.set(.10, .51, .51);
  }
  const bandCurve = new T.QuadraticBezierCurve3(
    new T.Vector3(-.81, .17, -.07), new T.Vector3(.01, 1.30, -.12), new T.Vector3(.81, .17, -.07));
  draw(head, new T.TubeGeometry(bandCurve, 24, .083, 10, false), dark);
  draw(head, new T.TubeGeometry(bandCurve, 24, .028, 8, false), accent, 0, .054);
  box(head, ember, [.088, .03, .028], [.39, -.30, .604], .011);

  const ball = new T.SphereGeometry(1, 15, 10);
  const casing = new T.CylinderGeometry(1, 1, 1, 13);
  const armMat = shell;
  const finger = new RoundedBoxGeometry(.067, .087, .14, 2, .024);
  const elbowAnchor = new T.Vector3();
  const diff = new T.Vector3();
  function arm(side: -1 | 1) {
    const upper = draw(scene, casing, armMat);
    const lower = draw(scene, casing, accent);
    const shoulder = draw(scene, ball, joint);
    const elbow = draw(scene, ball, joint);
    shoulder.scale.setScalar(.202);
    elbow.scale.setScalar(.135);
    const hand = new T.Group();
    scene.add(hand);
    box(hand, shell, [.29, .19, .27], [0, .005, 0], .072);
    for (let i = -1; i <= 1; i++) draw(hand, finger, joint, i * .075, -.041, .107);
    box(hand, accent, [.08, .075, .156], [side * .134, -.013, .03], .029);
    function link(obj: T.Mesh, a: T.Vector3, b: T.Vector3, radius: number) {
      diff.subVectors(b, a);
      const length = diff.length();
      obj.position.copy(a).addScaledVector(diff, .5);
      obj.scale.set(radius, length, radius);
      obj.quaternion.setFromUnitVectors(up, diff.multiplyScalar(1 / Math.max(length, .001)));
    }
    function update() {
      shoulder.position.set(body.position.x + side * .53, body.position.y - .13, body.position.z + .01);
      elbowAnchor.copy(shoulder.position).lerp(hand.position, .47);
      elbowAnchor.x += side * .24;
      elbowAnchor.y += .12;
      elbowAnchor.z -= .18;
      elbow.position.copy(elbowAnchor);
      link(upper, shoulder.position, elbow.position, .113);
      link(lower, elbow.position, hand.position, .098);
    }
    return { hand, update };
  }
  const left = arm(-1);
  const right = arm(1);
  const leftPoses: readonly Pose[] = [
    [0, -1.54, 1.28, .31], [.46, -1.48, 1.52, .48], [.96, -1.48, 1.31, .62],
    [2.30, -1.48, 1.31, 1.02], [2.67, -1.41, 1.49, .92], [3.2, -1.58, 1.31, .30],
    [5.58, -1.58, 1.31, .30], [6.1, -1.49, 1.50, .88], [6.43, -1.48, 1.31, 1.02],
    [7.22, -1.48, 1.31, .62], [7.58, -1.48, 1.47, .51], [8, -1.54, 1.28, .31],
  ];
  const rightPoses: readonly Pose[] = [
    [0, -.45, 1.27, .20], [2.35, -.45, 1.27, .20], [2.94, .31, 1.52, .29],
    [3.34, .56, 1.36, .54, -.15], [4.69, .56, 1.36, .54, .85], [5.04, .61, 1.59, .82, .42],
    [5.44, .97, 1.40, 1.19, .05], [5.71, .97, 1.201, 1.23], [5.98, .97, 1.45, 1.17],
    [6.60, -.45, 1.27, .20], [8, -.45, 1.27, .20],
  ];

  function pose(seconds: number) {
    const t = ((seconds % loopDuration) + loopDuration) % loopDuration;
    const phase = t / loopDuration * TAU;
    const rightFocus = gesture(t, 2.55, 4.6, 6.3);
    const leftFocus = gesture(t, .25, 1.65, 3.06);
    const nod = gesture(t, 5.55, 5.91, 6.33);
    body.position.y = 1.68 + .049 * Math.sin(phase * 2) - .045 * nod;
    head.rotation.y = .17 + .35 * rightFocus - .24 * leftFocus;
    head.rotation.x = .05 + .30 * leftFocus + .28 * nod;
    head.rotation.z = .075 * Math.sin(phase) - .11 * rightFocus;
    const blink = Math.max(gesture(t, 2.31, 2.42, 2.55), gesture(t, 6.52, 6.61, 6.73));
    leftEye.scale.y = rightEye.scale.y = 1 - .91 * blink;

    handPose(leftPoses, t, left.hand);
    handPose(rightPoses, t, right.hand);
    left.update();
    right.update();

    const ride = ease(T.MathUtils.clamp((t - .96) / 1.34, 0, 1))
      * (1 - ease(T.MathUtils.clamp((t - 6.43) / .79, 0, 1)));
    faders[0].position.z = .62 + .40 * ride;
    faders[1].position.z = .84;
    faders[2].position.z = .68;
    faders[3].position.z = .75;
    const turn = gesture(t, 3.34, 4.69, 7.85);
    dial.rotation.y = .31 - turn * 2.4;
    const press = gesture(t, 5.50, 5.71, 5.97);
    buttons[2].pad.position.y = 1.138 - .035 * press;
    buttons[2].mat.color.setHex(press > .6 ? 0xffbc91 : 0x6be8ff);

    for (let i = 0; i < 66; i++) {
      const u = i / 65;
      const envelope = Math.pow(Math.sin(Math.PI * u), .65);
      const signal = Math.sin(u * 39 - phase * 5) + .52 * Math.sin(u * 103 + phase * 8)
        + .22 * Math.sin(u * 193 - phase * 13);
      waveAttr.setXYZ(i, (u - .5) * 1.75, .28 + signal * envelope * (.09 + .075 * ride), .264);
    }
    waveAttr.needsUpdate = true;
    marker.position.x = -.82 + 1.64 * (.5 - .5 * Math.cos(phase));
    meters.forEach((meter, i) => {
      const strength = .045 + Math.abs(Math.sin(i * 1.58 + phase * 4)) * (.09 + .15 * ride);
      meter.scale.y = strength;
      meter.position.y = -.35 + strength * .5;
    });
    camera.position.copy(cameraPos);
    camera.position.x += .46 * Math.sin(phase);
    camera.position.y += .12 * Math.sin(phase);
    camera.lookAt(look);
  }

  let elapsed = 0;
  let lastFrame: number | undefined;
  let requested = false;
  let visible = true;
  let reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  let lost = false;

  function renderAt(t: number) {
    pose(t);
    if (!lost) renderer.render(scene, camera);
  }
  function frame(now: number) {
    if (lastFrame != null && now - lastFrame < 29) return;
    if (lastFrame != null) {
      elapsed += Math.min((now - lastFrame) / 1000, .07) * (reduced ? .58 : 1);
    }
    lastFrame = now;
    renderAt(elapsed);
  }
  function updateLoop() {
    lastFrame = undefined;
    renderer.setAnimationLoop(!lost && requested && visible && !document.hidden && !document.documentElement.classList.contains('window-minimized') ? frame : null);
  }
  function resize() {
    const w = Math.max(1, host.clientWidth);
    const h = Math.max(1, host.clientHeight);
    const ratio = w / h;
    const half = Math.max(2.36, 3.84 / ratio);
    camera.left = -half * ratio;
    camera.right = half * ratio;
    camera.top = half;
    camera.bottom = -half;
    camera.updateProjectionMatrix();
    renderer.setSize(w, h, false);
    renderAt(elapsed);
  }
  function changeMotion() {
    reduced = motion.matches;
  }
  function contextLost() {
    lost = true;
    updateLoop();
    onContextLoss?.();
  }

  host.appendChild(renderer.domElement);
  renderer.domElement.addEventListener("webglcontextlost", contextLost);
  const sizeObserver = new ResizeObserver(resize);
  sizeObserver.observe(host);
  const visibility = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    updateLoop();
  });
  visibility.observe(host);
  document.addEventListener("visibilitychange", updateLoop);
  document.addEventListener("bruma-window-visibility", updateLoop);
  motion.addEventListener("change", changeMotion);
  resize();

  return {
    renderAt(seconds: number) {
      elapsed = seconds;
      renderAt(seconds);
    },
    setRunning(value: boolean) {
      if (requested === value) return;
      requested = value;
      updateLoop();
    },
    dispose() {
      renderer.setAnimationLoop(null);
      sizeObserver.disconnect();
      visibility.disconnect();
      document.removeEventListener("visibilitychange", updateLoop);
      document.removeEventListener("bruma-window-visibility", updateLoop);
      motion.removeEventListener("change", changeMotion);
      renderer.domElement.removeEventListener("webglcontextlost", contextLost);
      for (const geometry of geometries) geometry.dispose();
      for (const mat of materials) mat.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    },
  };
}
