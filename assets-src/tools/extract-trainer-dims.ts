/**
 * Extracts exact physics dimensions from src/physics/aircraft.ts (TRAINER)
 * and loft/hinge profile constants matching src/renderer/trainer.ts into
 * assets-src/aircraft/trainer180/dims.json.
 *
 * Temporary bridge until Claude publishes aircraft.toml on main:
 * build_exterior.py isolates this reader in load_aircraft_spec() so swapping
 * to aircraft.toml requires changing only that loader function.
 */
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { TRAINER } from '../../src/physics/aircraft';
import { DEG } from '../../src/physics/math';

const here = dirname(fileURLToPath(import.meta.url));
const outPath = resolve(here, '../aircraft/trainer180/dims.json');

const spec = {
  schemaVersion: 1,
  note: 'Derived from src/physics/aircraft.ts (TRAINER, Body FRD) and src/renderer/trainer.ts (Model space: x fwd, y up, z right).',
  id: TRAINER.id,
  name: TRAINER.name,
  physicsBodyFRD: {
    emptyMassKg: TRAINER.emptyMass,
    payloadMassKg: TRAINER.payloadMass,
    fuelCapacityKg: TRAINER.fuelCapacity,
    fuelPositionBodyM: TRAINER.fuelPosition,
    wingAreaM2: TRAINER.wingArea,
    wingSpanM: TRAINER.wingSpan,
    meanChordM: TRAINER.chord,
    propDiameterM: TRAINER.propDiameter,
    limitsRad: TRAINER.limits,
    surfaces: TRAINER.surfaces,
    gear: TRAINER.gear,
  },
  profileModelSpace: {
    fuselageStations: [
      [2.17, 0.1, -0.15, 0.17],
      [2.08, 0.28, -0.29, 0.38],
      [1.82, 0.41, -0.4, 0.5],
      [1.25, 0.53, -0.44, 0.55],
      [1.02, 0.6, -0.45, 0.56],
      [0.72, 0.85, -0.46, 0.57],
      [0.38, 1.04, -0.46, 0.575],
      [-0.3, 1.07, -0.46, 0.57],
      [-0.9, 1.04, -0.42, 0.54],
      [-1.6, 0.86, -0.32, 0.44],
      [-2.6, 0.62, -0.14, 0.3],
      [-3.6, 0.44, 0.02, 0.18],
      [-4.6, 0.3, 0.12, 0.075],
      [-4.98, 0.26, 0.16, 0.02],
    ],
    superellipseExponent: 0.77,
    wing: {
      topY: 1.06,
      rootSpan: 0.5,
      breakSpan: 2.75,
      tipSpan: 5.5,
      rootLeadingX: 0.86,
      rootChord: 1.62,
      tipChord: 1.13,
      hingeChordFraction: 0.74,
      dihedralRad: 1.5 * DEG,
      flapSpan: [0.62, 2.75],
      aileronSpan: [3.05, 5.1],
      fixedTrailingSpans: [
        [0.5, 0.62],
        [2.75, 3.05],
        [5.1, 5.5],
      ],
      strutRootModel: [0.1, -0.2, 0.52],
      strutTipSpan: 2.95,
      strutTipDropY: 0.08,
      airfoil: { thickness: 0.12, camber: 0.02, camberPos: 0.4 },
    },
    horizontalTail: {
      spanRange: [0.05, 1.72],
      chordRange: [1.22, 0.72],
      leadingXRange: [-3.92, -4.16],
      planeY: 0.2,
      hingeChordFraction: 0.62,
      hingeX: -3.92 - 0.62 * 1.22,
      trimTabLocalOffset: [-0.34, 0.0, -0.5],
      trimTabBoxSize: [0.1, 0.012, 0.42],
      airfoil: { thickness: 0.1, camber: 0.0, camberPos: 0.4 },
    },
    verticalTail: {
      heightRange: [0.3, 1.86],
      chordRange: [1.52, 0.68],
      leadingXRange: [-3.32, -4.42],
      hingeChordFraction: 0.72,
      hingeLowModel: [-3.32 - 0.72 * 1.52, 0.3, 0.0],
      hingeHighModel: [-4.42 - 0.72 * 0.68, 1.86, 0.0],
      airfoil: { thickness: 0.09, camber: 0.0, camberPos: 0.4 },
    },
    propeller: {
      hubModel: [2.2, 0.02, 0.0],
    },
    mainGearLeafRoot: {
      rootY: -0.38,
      rootAbsZ: 0.44,
    },
    cabin: {
      yokePivotModel: [0.72, 0.3, -0.27],
    },
    lightsModel: {
      beacon: [-4.86, 1.92, 0.0],
      tailStrobe: [-5.02, 0.27, 0.0],
      landingSpanLeft: 1.7,
    },
  },
};

await mkdir(dirname(outPath), { recursive: true });
await writeFile(outPath, `${JSON.stringify(spec, null, 2)}\n`, 'utf8');
console.log(`Wrote ${outPath}`);
