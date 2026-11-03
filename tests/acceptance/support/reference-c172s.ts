/**
 * Published reference data for the acceptance suite.
 *
 * Source: Cessna Model 172S Information Manual, Original Issue 8 July 1998,
 * Revision 5, 19 July 2004 (a duplicate of the POH at time of issue).
 * Page numbers are the handbook's own. Figures assume 2550 lb, standard
 * atmosphere, level dry hard runway and no wind unless stated (page iv).
 */

export const POUND = 0.45359237;
export const FOOT = 0.3048;
export const KNOT = 1852 / 3600;
export const NM = 1852;
export const FPM = FOOT / 60;
/** Fuel density the handbook's weight tables use. */
export const FUEL_KG_PER_US_GAL = 6 * POUND;
export const GPH = FUEL_KG_PER_US_GAL / 3600;

export const POH = {
  source: 'Cessna 172S Information Manual, Rev. 5, 19 July 2004',
  grossWeightLb: 2550,

  /** Figure 5-3, page 5-12: power off, most rearward CG, KCAS. */
  stallKcas: {
    flapsUp: { bank0: 53, bank30: 57, bank45: 63, bank60: 75 },
    flaps10: { bank0: 50, bank30: 54, bank45: 59, bank60: 71 },
    flaps30: { bank0: 48, bank30: 52, bank45: 57, bank60: 68 },
  },

  /** Page 4-30: the horn sounds 5 to 10 knots above the stall in all configurations. */
  stallWarningMarginKt: { min: 5, max: 10 },

  /** Figure 5-6, page 5-17: full throttle, flaps up. */
  climb: {
    /** Page iii, standard day. */
    seaLevelFpm: 730,
    seaLevelKias: 74,
    /** 8000 ft row, 0 C column, which is within 1 C of standard. */
    at8000FtFpm: 405,
    at8000FtKias: 72,
    serviceCeilingFt: 14000,
  },

  /** Section 2 (Limitations), powerplant note: static RPM range at full throttle. */
  staticRpm: { min: 2300, max: 2400 },

  /** Figure 5-8, page 5-20: 8000 ft pressure altitude, standard temperature. */
  cruise8000Ft: [
    { rpm: 2700, percentBhp: 77, ktas: 124, gph: 10.4 },
    { rpm: 2500, percentBhp: 61, ktas: 112, gph: 8.6 },
  ],

  /** Page iii, short-field technique. Lift-off 51 KIAS, 56 KIAS at 50 ft, flaps 10 (page 5-14). */
  takeoff: { groundRollFt: 960, over50FtFt: 1630, liftOffKias: 51, at50FtKias: 56, flapsDeg: 10 },

  /** Page iii, short-field technique: flaps 30, power off, maximum braking, 61 KIAS at 50 ft. */
  landing: { groundRollFt: 575, over50FtFt: 1335, at50FtKias: 61, flapsDeg: 30 },

  /** Figure 3-1, page 3-14: 68 KIAS, propeller windmilling, flaps up. Read from the chart line. */
  glide: { kias: 68, groundNmFrom12000Ft: 18 },

  geometry: {
    wingAreaSqFt: 174,
    propDiameterIn: 76,
    wheelBaseIn: 65,
    /** Propeller clearance at normal ground attitude, Figure 1-1. */
    propClearanceIn: 11.25,
    usableFuelGal: 53,
    powerBhp: 180,
    redlineRpm: 2700,
  },
} as const;

/**
 * Additional handbook rows, originally kept back and subsequently used for calibration.
 * They now provide envelope regression coverage, not blind validation.
 * Altitudes are pressure altitude in feet and temperatures are outside air in Celsius.
 */
export const HELD_OUT = {
  /** Figure 5-6, page 5-17. */
  climb: [
    { altitudeFt: 0, kias: 74, oatC: -20, fpm: 855 },
    { altitudeFt: 0, kias: 74, oatC: 40, fpm: 645 },
    { altitudeFt: 2000, kias: 73, oatC: 20, fpm: 625 },
    { altitudeFt: 4000, kias: 73, oatC: 0, fpm: 620 },
    { altitudeFt: 6000, kias: 73, oatC: 20, fpm: 450 },
    { altitudeFt: 10000, kias: 72, oatC: 0, fpm: 300 },
    { altitudeFt: 12000, kias: 72, oatC: -20, fpm: 255 },
  ],
  /** Figure 5-8, pages 5-19 and 5-20. `deltaC` is the column: -20, 0 or +20 from standard. */
  cruise: [
    { altitudeFt: 2000, rpm: 2550, deltaC: 0, ktas: 118, gph: 10.5 },
    { altitudeFt: 4000, rpm: 2500, deltaC: 0, ktas: 115, gph: 9.5 },
    { altitudeFt: 4000, rpm: 2300, deltaC: 0, ktas: 102, gph: 7.7 },
    { altitudeFt: 6000, rpm: 2500, deltaC: 0, ktas: 114, gph: 9.0 },
    { altitudeFt: 6000, rpm: 2300, deltaC: 0, ktas: 101, gph: 7.4 },
    { altitudeFt: 8000, rpm: 2700, deltaC: -20, ktas: 125, gph: 11.1 },
    { altitudeFt: 8000, rpm: 2700, deltaC: 20, ktas: 123, gph: 9.7 },
    { altitudeFt: 10000, rpm: 2700, deltaC: 0, ktas: 123, gph: 9.8 },
    { altitudeFt: 10000, rpm: 2500, deltaC: 0, ktas: 111, gph: 8.2 },
    { altitudeFt: 12000, rpm: 2650, deltaC: 0, ktas: 119, gph: 8.9 },
    { altitudeFt: 12000, rpm: 2500, deltaC: 0, ktas: 109, gph: 7.8 },
  ],
  /** Figure 5-4, page 5-14. */
  takeoff: [
    { altitudeFt: 0, oatC: 0, groundRollFt: 860, over50FtFt: 1465 },
    { altitudeFt: 0, oatC: 30, groundRollFt: 1070, over50FtFt: 1810 },
    { altitudeFt: 4000, oatC: 0, groundRollFt: 1235, over50FtFt: 2120 },
    { altitudeFt: 4000, oatC: 20, groundRollFt: 1440, over50FtFt: 2480 },
  ],
  /** Short Field Landing Distance table, Section 5. */
  landing: [
    { altitudeFt: 0, oatC: 0, groundRollFt: 545 },
    { altitudeFt: 0, oatC: 40, groundRollFt: 625 },
    { altitudeFt: 4000, oatC: 10, groundRollFt: 655 },
    { altitudeFt: 8000, oatC: 0, groundRollFt: 735 },
    { altitudeFt: 8000, oatC: 40, groundRollFt: 840 },
  ],
} as const;

/**
 * Tolerances are fixed here, before any result is seen, and must not be widened
 * to make a test pass. A widening needs a stated reason in tests/acceptance/README.md.
 */
export const TOLERANCE = {
  stallKcas: 3,
  climbFraction: 0.1,
  cruiseRpm: 75,
  cruiseFuelFraction: 0.1,
  fullThrottleKtas: 1,
  takeoffRollFraction: 0.1,
  takeoffOver50FtFraction: 0.15,
  landingRollFraction: 0.15,
  glideRatioFraction: 0.15,
} as const;
