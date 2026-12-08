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

  private extrudeLines: THREE.LineSegments | null = null;
  private travelLines: THREE.LineSegments | null = null;
  private currentIr: ToolpathIR | null = null;
  private currentMode: HeatmapMode = "flow";
  private visibleFraction = 1;
  private showTravel = true;
  private extrudeVertexCount = 0;
  private travelVertexCount = 0;
  private centerOffset = new THREE.Vector3();
  private boundingRadius = 40;
  private animId = 0;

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

    this.resizeObserver = new ResizeObserver(() => this.handleResize());
    this.resizeObserver.observe(host);

    const animate = (): void => {
      this.animId = requestAnimationFrame(animate);
      this.controls.update();
      this.renderer.render(this.scene, this.camera);
    };
    animate();
  }

  setToolpath(ir: ToolpathIR, mode: HeatmapMode, refitCamera = false): HeatmapRange {
    this.currentIr = ir;
    this.currentMode = mode;
    const range = this.rebuildGeometry();
    if (refitCamera) {
      this.resetCamera();
    }
    return range;
  }

  setHeatmapMode(mode: HeatmapMode): HeatmapRange {
    this.currentMode = mode;
    return this.rebuildGeometry();
  }

  setShowTravel(show: boolean): void {
    this.showTravel = show;
    if (this.travelLines) {
      this.travelLines.visible = show;
    }
  }

  setVisibleFraction(fraction: number): void {
    this.visibleFraction = Math.max(0, Math.min(1, fraction));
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
    this.resizeObserver.disconnect();
    this.disposeMeshes();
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

    let cur: [number, number, number] = [0, 0, 0];
    const tmpColor = new THREE.Color();

    for (let i = 0; i < ir.segments.length; i++) {
      const seg = ir.segments[i];
      if (seg.kind === "layer_mark" || seg.kind === "tool_change" || seg.kind === "dwell_extrude") {
        continue;
      }
      if (seg.kind === "travel") {
        if (i > 0) {
          this.pushLine(travPositions, cur, seg.end_mm);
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
      }
      cur = seg.end_mm;
    }

    const extGeom = new THREE.BufferGeometry();
    extGeom.setAttribute("position", new THREE.Float32BufferAttribute(extPositions, 3));
    extGeom.setAttribute("color", new THREE.Float32BufferAttribute(extColors, 3));
    const extMat = new THREE.LineBasicMaterial({ vertexColors: true });
    this.extrudeLines = new THREE.LineSegments(extGeom, extMat);
    this.extrudeVertexCount = extPositions.length / 3;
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
    this.travelVertexCount = travPositions.length / 3;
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
      const pairs = Math.floor(this.extrudeVertexCount / 2);
      const count = Math.max(0, Math.round(pairs * this.visibleFraction)) * 2;
      this.extrudeLines.geometry.setDrawRange(0, count);
    }
    if (this.travelLines) {
      const pairs = Math.floor(this.travelVertexCount / 2);
      const count = Math.max(0, Math.round(pairs * this.visibleFraction)) * 2;
      this.travelLines.geometry.setDrawRange(0, count);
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
      case "calib":
        out.setHex(0xa78bfa);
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
