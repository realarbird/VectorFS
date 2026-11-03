import {
  add,
  cross,
  DEG,
  qEuler,
  qmul,
  rotate,
  scale,
  slerp,
  sub,
  unit,
  type Quat,
  type Vec3,
} from '../physics/math';
import { fromECEF, nedBasis } from '../physics/geodesy';
import type { SimulationSnapshot } from '../physics/types';
import type { WorldTerrain } from '../world/terrain';

export type CameraMode = 'cockpit' | 'chase' | 'flyby' | 'drone';
export interface CameraPose {
  eye: Vec3;
  forward: Vec3;
  up: Vec3;
  fov: number;
}

/** Design eye of the left seat, body FRD metres from the aircraft reference point. */
const PILOT_EYE: Vec3 = [0.34, -0.27, -0.73];
const CHASE_OFFSET: Vec3 = [-15, 0, -3.4];
const CAMERA_CLEARANCE = 1.7;
const FLYBY_RANGE = 460;
const DRONE_RADIUS = 34;
const DRONE_ELEVATION = 13 * DEG;
const COCKPIT_LOOK_DOWN = qEuler(0, -4.5 * DEG, 0);

/** Computes ECEF eye poses; all downstream rendering is relative to `eye`. */
export class CameraRig {
  mode: CameraMode = 'chase';
  private smoothed: Quat | undefined;
  private flybyPoint: Vec3 | undefined;
  private orbit = 2.4;

  constructor(private readonly terrain: WorldTerrain) {}

  setMode(mode: CameraMode): void {
    this.mode = mode;
    this.smoothed = undefined;
    this.flybyPoint = undefined;
  }

  update(snapshot: SimulationSnapshot, dt: number): CameraPose {
    const { position, attitude, velocity } = snapshot.state;
    const geo = fromECEF(position),
      [north, east, down] = nedBasis(geo.lat, geo.lon),
      localUp = scale(down, -1);
    switch (this.mode) {
      case 'cockpit': {
        const view = qmul(attitude, COCKPIT_LOOK_DOWN);
        return {
          eye: add(position, rotate(attitude, PILOT_EYE)),
          forward: rotate(view, [1, 0, 0]),
          up: rotate(view, [0, 0, -1]),
          fov: 62 * DEG,
        };
      }
      case 'chase': {
        this.smoothed = this.smoothed ? slerp(this.smoothed, attitude, 1 - Math.exp(-dt * 4.5)) : attitude;
        const eye = this.clear(add(position, rotate(this.smoothed, CHASE_OFFSET)));
        return {
          eye,
          forward: unit(sub(add(position, rotate(attitude, [3, 0, -0.4])), eye)),
          up: localUp,
          fov: 52 * DEG,
        };
      }
      case 'flyby': {
        const speed = Math.hypot(...velocity),
          along = speed > 3 ? unit(velocity) : rotate(attitude, [1, 0, 0]);
        const away = this.flybyPoint
          ? Math.hypot(...sub(position, this.flybyPoint))
          : Number.POSITIVE_INFINITY;
        if (!this.flybyPoint || away > FLYBY_RANGE) {
          const side = unit(cross(along, localUp));
          this.flybyPoint = this.clear(
            add(add(add(position, scale(along, FLYBY_RANGE * 0.62)), scale(side, 34)), scale(localUp, 9)),
          );
        }
        const distance = Math.hypot(...sub(position, this.flybyPoint));
        return {
          eye: this.flybyPoint,
          forward: unit(sub(position, this.flybyPoint)),
          up: localUp,
          fov: Math.max(9, Math.min(50, 1500 / Math.max(distance, 1))) * DEG,
        };
      }
      case 'drone': {
        this.orbit += dt * 0.13;
        const horizontal = add(scale(north, Math.cos(this.orbit)), scale(east, Math.sin(this.orbit)));
        const eye = this.clear(
          add(
            add(position, scale(horizontal, DRONE_RADIUS * Math.cos(DRONE_ELEVATION))),
            scale(localUp, DRONE_RADIUS * Math.sin(DRONE_ELEVATION)),
          ),
        );
        return { eye, forward: unit(sub(position, eye)), up: localUp, fov: 46 * DEG };
      }
    }
  }

  /** Lifts a camera point above the shared terrain surface. */
  private clear(point: Vec3): Vec3 {
    const geo = fromECEF(point),
      ground = this.terrain.surfaceEllipsoid(geo.lat, geo.lon);
    if (!(geo.altitude < ground + CAMERA_CLEARANCE)) return point;
    return add(point, scale(nedBasis(geo.lat, geo.lon)[2], geo.altitude - ground - CAMERA_CLEARANCE));
  }
}
