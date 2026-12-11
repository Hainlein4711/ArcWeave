import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { HeatmapMode, SegmentMetric, ToolpathIR, ToolpathSegment } from "./types";

export interface HeatmapRange {
  label: string;
}

export class ToolpathViewer {
  private readonly host: HTMLElement;
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene: THREE.Scene;
  private readonly camera: THREE.PerspectiveCamera;
  private readonly controls: OrbitControls;
  private readonly resizeObserver: ResizeObserver;
  private readonly nozzleMesh: THREE.Mesh;

  private extrudeLines: THREE.LineSegments | null = null;
  private travelLines: THREE.LineSegments | null = null;
  private currentIr: ToolpathIR | null = null;
  private currentMode: HeatmapMode = "flow";
  private visibleExtrudeCount = 0;
  private showTravel = true;
  private extrudeSegmentCount = 0;
  private travelCountAtExtrude: number[] = [0];
  private extrudeEndpoints = new Float32Array(0);
  private layerStops: number[] = [];
  private centerOffset = new THREE.Vector3();
  private boundingRadius = 40;
  private animId = 0;

  private onCanvasClick: (() => void) | null = null;
  private downX = 0;
  private downY = 0;
  private downTime = 0;

  private readonly handlePointerDown = (ev: PointerEvent): void => {
    if (ev.button === 0) {
      this.downX = ev.clientX;
      this.downY = ev.clientY;
      this.downTime = performance.now();
    }
  };

  private readonly handlePointerUp = (ev: PointerEvent): void => {
    if (ev.button !== 0 || !this.onCanvasClick) return;
    const dist = Math.hypot(ev.clientX - this.downX, ev.clientY - this.downY);
    const elapsed = performance.now() - this.downTime;
    if (dist < 5 && elapsed < 350) {
      this.onCanvasClick();
    }
  };

  constructor(host: HTMLElement) {
    this.host = host;
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.setSize(Math.max(host.clientWidth, 1), Math.max(host.clientHeight, 1));
    host.appendChild(this.renderer.domElement);

    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(
      40,
      Math.max(host.clientWidth, 1) / Math.max(host.clientHeight, 1),
      0.1,
      4000
    );
    this.camera.position.set(85, 65, 85);

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.08;

    const grid = new THREE.GridHelper(240, 24, 0x334155, 0x1e293b);
    this.scene.add(grid);

    const axes = new THREE.AxesHelper(18);
    axes.position.set(0, 0.05, 0);
    this.scene.add(axes);

    const nozzleGeom = new THREE.ConeGeometry(1.15, 3.8, 14);
    nozzleGeom.rotateX(Math.PI);
    nozzleGeom.translate(0, 1.9, 0);
    const nozzleMat = new THREE.MeshBasicMaterial({ color: 0xfacc15 });
    this.nozzleMesh = new THREE.Mesh(nozzleGeom, nozzleMat);
    this.nozzleMesh.visible = false;
    this.scene.add(this.nozzleMesh);

    this.renderer.domElement.addEventListener("pointerdown", this.handlePointerDown);
    this.renderer.domElement.addEventListener("pointerup", this.handlePointerUp);

    this.resizeObserver = new ResizeObserver(() => this.handleResize());
    this.resizeObserver.observe(host);

    const animate = (): void => {
      this.animId = requestAnimationFrame(animate);
      this.controls.update();
      this.renderer.render(this.scene, this.camera);
    };
    animate();
  }

  setOnCanvasClick(handler: (() => void) | null): void {
    this.onCanvasClick = handler;
  }

  setToolpath(ir: ToolpathIR, mode: HeatmapMode, refitCamera = false): HeatmapRange {
    this.currentIr = ir;
    this.currentMode = mode;
    const range = this.rebuildGeometry();
    this.visibleExtrudeCount = this.extrudeSegmentCount;
    this.applyDrawRanges();
    if (refitCamera) {
      this.resetCamera();
    }
    return range;
  }

  setHeatmapMode(mode: HeatmapMode): HeatmapRange {
    const prevCount = this.visibleExtrudeCount;
    this.currentMode = mode;
    const range = this.rebuildGeometry();
    this.visibleExtrudeCount = Math.min(prevCount, this.extrudeSegmentCount);
    this.applyDrawRanges();
    return range;
  }

  setShowTravel(show: boolean): void {
    this.showTravel = show;
    if (this.travelLines) {
      this.travelLines.visible = show;
    }
  }

  getTotalExtrudeSegments(): number {
    return this.extrudeSegmentCount;
  }

  getLayerStops(): number[] {
    return this.layerStops;
  }

  setVisibleSegments(extrudeCount: number): void {
    this.visibleExtrudeCount = Math.max(
      0,
      Math.min(this.extrudeSegmentCount, Math.round(extrudeCount))
    );
    this.applyDrawRanges();
  }

  resetCamera(): void {
    const dist = Math.max(this.boundingRadius * 2.35, 40);
    const targetY = this.boundingRadius * 0.32;
    this.controls.target.set(0, targetY, 0);
    this.camera.position.set(dist * 0.72, dist * 0.56, dist * 0.72);
    this.controls.update();
  }

  dispose(): void {
    cancelAnimationFrame(this.animId);
    this.renderer.domElement.removeEventListener("pointerdown", this.handlePointerDown);
    this.renderer.domElement.removeEventListener("pointerup", this.handlePointerUp);
    this.resizeObserver.disconnect();
    this.disposeMeshes();
    this.nozzleMesh.geometry.dispose();
    (this.nozzleMesh.material as THREE.Material).dispose();
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  private handleResize(): void {
    const w = Math.max(this.host.clientWidth, 1);
    const h = Math.max(this.host.clientHeight, 1);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h);
  }

  private disposeMeshes(): void {
    if (this.extrudeLines) {
      this.scene.remove(this.extrudeLines);
      this.extrudeLines.geometry.dispose();
      (this.extrudeLines.material as THREE.Material).dispose();
      this.extrudeLines = null;
    }
    if (this.travelLines) {
      this.scene.remove(this.travelLines);
      this.travelLines.geometry.dispose();
      (this.travelLines.material as THREE.Material).dispose();
      this.travelLines = null;
    }
  }

  private rebuildGeometry(): HeatmapRange {
    this.disposeMeshes();
    const ir = this.currentIr;
    if (!ir) {
      this.extrudeSegmentCount = 0;
      this.travelCountAtExtrude = [0];
      this.extrudeEndpoints = new Float32Array(0);
      this.layerStops = [];
      return { label: "—" };
    }

    const bounds = ir.diagnostics.summary.bounds_mm;
    const cx = 0.5 * (bounds.min[0] + bounds.max[0]);
    const cy = 0.5 * (bounds.min[1] + bounds.max[1]);
    const baseZ = bounds.min[2];
    this.centerOffset.set(cx, cy, baseZ);

    const dx = bounds.max[0] - bounds.min[0];
    const dy = bounds.max[1] - bounds.min[1];
    const dz = bounds.max[2] - bounds.min[2];
    this.boundingRadius = Math.max(0.5 * Math.hypot(dx, dy, dz), 18);

    const [minVal, maxVal, legendLabel] = computeRange(ir, this.currentMode);

    const extPositions: number[] = [];
    const extColors: number[] = [];
    const travPositions: number[] = [];
    const endpoints: number[] = [];
    const travelMap: number[] = [0];
    const marks: number[] = [];

    let cur: [number, number, number] = [0, 0, 0];
    let extrudeCount = 0;
    let travelCount = 0;
    const tmpColor = new THREE.Color();

    for (let i = 0; i < ir.segments.length; i++) {
      const seg = ir.segments[i];
      if (seg.kind === "layer_mark") {
        if (extrudeCount > (marks[marks.length - 1] ?? 0)) {
          marks.push(extrudeCount);
        }
        continue;
      }
      if (seg.kind === "tool_change" || seg.kind === "dwell_extrude") {
        continue;
      }
      if (seg.kind === "travel") {
        if (i > 0) {
          this.pushLine(travPositions, cur, seg.end_mm);
          travelCount++;
        }
        cur = seg.end_mm;
        continue;
      }

      if (i > 0) {
        this.pushLine(extPositions, cur, seg.end_mm);
        const metric = ir.diagnostics.segment_metrics[i];
        segmentColor(seg, metric, this.currentMode, minVal, maxVal, tmpColor);
        extColors.push(tmpColor.r, tmpColor.g, tmpColor.b);
        extColors.push(tmpColor.r, tmpColor.g, tmpColor.b);
        endpoints.push(
          seg.end_mm[0] - this.centerOffset.x,
          seg.end_mm[2] - this.centerOffset.z,
          -(seg.end_mm[1] - this.centerOffset.y)
        );
        extrudeCount++;
        travelMap.push(travelCount);
      }
      cur = seg.end_mm;
    }

    if (extrudeCount > 0 && marks[marks.length - 1] !== extrudeCount) {
      marks.push(extrudeCount);
    }
    if (marks.length < 2 && extrudeCount > 0) {
      marks.length = 0;
      const syntheticLayers = Math.min(20, extrudeCount);
      for (let k = 1; k <= syntheticLayers; k++) {
        const stop = Math.round((k / syntheticLayers) * extrudeCount);
        if (stop > (marks[marks.length - 1] ?? 0)) {
          marks.push(stop);
        }
      }
    }

    this.extrudeSegmentCount = extrudeCount;
    this.travelCountAtExtrude = travelMap;
    this.extrudeEndpoints = new Float32Array(endpoints);
    this.layerStops = marks;

    const extGeom = new THREE.BufferGeometry();
    extGeom.setAttribute("position", new THREE.Float32BufferAttribute(extPositions, 3));
    extGeom.setAttribute("color", new THREE.Float32BufferAttribute(extColors, 3));
    const extMat = new THREE.LineBasicMaterial({ vertexColors: true });
    this.extrudeLines = new THREE.LineSegments(extGeom, extMat);
    this.scene.add(this.extrudeLines);

    const travGeom = new THREE.BufferGeometry();
    travGeom.setAttribute("position", new THREE.Float32BufferAttribute(travPositions, 3));
    const travMat = new THREE.LineBasicMaterial({
      color: 0x64748b,
      transparent: true,
      opacity: 0.24,
    });
    this.travelLines = new THREE.LineSegments(travGeom, travMat);
    this.travelLines.visible = this.showTravel;
    this.scene.add(this.travelLines);

    this.applyDrawRanges();
    return { label: legendLabel };
  }

  private pushLine(target: number[], a: [number, number, number], b: [number, number, number]): void {
    // Convert ArcWeave Z-up mm -> Three.js Y-up mm centered on XY origin with min Z on y=0.
    target.push(
      a[0] - this.centerOffset.x,
      a[2] - this.centerOffset.z,
      -(a[1] - this.centerOffset.y),
      b[0] - this.centerOffset.x,
      b[2] - this.centerOffset.z,
      -(b[1] - this.centerOffset.y)
    );
  }

  private applyDrawRanges(): void {
    if (this.extrudeLines) {
      this.extrudeLines.geometry.setDrawRange(0, this.visibleExtrudeCount * 2);
    }
    if (this.travelLines) {
      const travCount = this.travelCountAtExtrude[this.visibleExtrudeCount] ?? 0;
      this.travelLines.geometry.setDrawRange(0, travCount * 2);
    }
    if (this.visibleExtrudeCount > 0 && this.visibleExtrudeCount < this.extrudeSegmentCount) {
      const idx = (this.visibleExtrudeCount - 1) * 3;
      this.nozzleMesh.position.set(
        this.extrudeEndpoints[idx],
        this.extrudeEndpoints[idx + 1],
        this.extrudeEndpoints[idx + 2]
      );
      this.nozzleMesh.visible = true;
    } else {
      this.nozzleMesh.visible = false;
    }
  }
}

function computeRange(ir: ToolpathIR, mode: HeatmapMode): [number, number, string] {
  if (mode === "role") {
    return [0, 1, "Roles"];
  }
  let min = Number.POSITIVE_INFINITY;
  let max = Number.NEGATIVE_INFINITY;
  for (let i = 1; i < ir.segments.length; i++) {
    if (ir.segments[i].kind !== "extrude") {
      continue;
    }
    const m = ir.diagnostics.segment_metrics[i];
    if (!m) {
      continue;
    }
    const v = metricValue(m, mode);
    if (v < min) min = v;
    if (v > max) max = v;
  }
  if (!Number.isFinite(min) || !Number.isFinite(max)) {
    return [0, 1, "—"];
  }
  const unit =
    mode === "flow"
      ? "mm³/s"
      : mode === "speed"
        ? "mm/s"
        : mode === "overhang"
          ? "°"
          : "mm";
  return [min, max, `${min.toFixed(1)} – ${max.toFixed(1)} ${unit}`];
}

function metricValue(m: SegmentMetric, mode: HeatmapMode): number {
  switch (mode) {
    case "flow":
      return m.volumetric_flow_mm3_s;
    case "speed":
      return m.speed_mm_s;
    case "overhang":
      return m.overhang_deg;
    case "collision":
      return m.collision_margin_mm;
    case "role":
      return 0;
  }
}

function segmentColor(
  seg: ToolpathSegment,
  metric: SegmentMetric | undefined,
  mode: HeatmapMode,
  minVal: number,
  maxVal: number,
  out: THREE.Color
): void {
  if (mode === "role") {
    switch (seg.role) {
      case "bottom":
        out.setHex(0xf59e0b);
        return;
      case "free_strand":
      case "bridge":
        out.setHex(0x22d3ee);
        return;
      case "non_planar_wall":
        out.setHex(0x34d399);
        return;
      case "non_planar_top":
        out.setHex(0xf472b6);
        return;
      case "infill":
        out.setHex(0x94a3b8);
        return;
      case "calib":
        out.setHex(0xa78bfa);
        return;
      case "skirt":
        out.setHex(0xe5e7eb);
        return;
      default:
        out.setHex(0x60a5fa);
        return;
    }
  }

  const val = metric ? metricValue(metric, mode) : minVal;
  if (mode === "collision") {
    if (val < 0) {
      out.setHex(0xef4444);
      return;
    }
    const safeT = Math.max(0, Math.min(1, val / 10));
    out.setRGB(0.95 - safeT * 0.72, 0.35 + safeT * 0.55, 0.25 + safeT * 0.65);
    return;
  }

  const span = maxVal - minVal;
  const t = span > 1e-4 ? Math.max(0, Math.min(1, (val - minVal) / span)) : 0.6;
  if (t < 0.35) {
    const u = t / 0.35;
    out.setRGB(0.2 - u * 0.02, 0.7 + u * 0.18, 0.98 - u * 0.1);
  } else if (t < 0.7) {
    const u = (t - 0.35) / 0.35;
    out.setRGB(0.18 + u * 0.78, 0.88 - u * 0.16, 0.88 - u * 0.68);
  } else {
    const u = (t - 0.7) / 0.3;
    out.setRGB(0.96, 0.72 - u * 0.42, 0.2 - u * 0.06);
  }
}
