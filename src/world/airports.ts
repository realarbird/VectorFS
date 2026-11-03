import { DEG } from '../physics/math';
import { WGS84_A, WGS84_E2, type Geodetic } from '../physics/geodesy';
import { RAW_AIRPORTS, type RawRunway } from './airportData';

/** Generic three-degree approach path; OurAirports carries no procedure data. */
export const GLIDE_SLOPE = 3 * DEG;

export interface Runway {
  /** Designator of the end at lat/lon, for example 27R. */
  id: string;
  lat: number;
  lon: number;
  endLat: number;
  endLon: number;
  /** MSL metres at each end. */
  elevation: number;
  endElevation: number;
  width: number;
  length: number;
  /** True heading of travel from lat/lon toward endLat/endLon, radians. */
  heading: number;
  /** Landing threshold offset along the runway, metres. */
  displaced?: number;
  /** EGM96 undulation at lat/lon, metres. */
  undulation?: number;
}

export interface Airport {
  icao: string;
  name: string;
  lat: number;
  lon: number;
  elevation: number;
  runways: Runway[];
}

function metresPerRadian(lat: number): [number, number] {
  const w = 1 - WGS84_E2 * Math.sin(lat) ** 2;
  return [(WGS84_A * (1 - WGS84_E2)) / w ** 1.5, (WGS84_A / Math.sqrt(w)) * Math.cos(lat)];
}

function runway(raw: RawRunway): Runway {
  const lat = raw.lat * DEG,
    lon = raw.lon * DEG,
    endLat = raw.endLat * DEG,
    endLon = raw.endLon * DEG;
  const [north, east] = metresPerRadian((lat + endLat) / 2);
  const dn = (endLat - lat) * north,
    de = (endLon - lon) * east;
  return {
    id: raw.id,
    lat,
    lon,
    endLat,
    endLon,
    elevation: raw.elevation,
    endElevation: raw.endElevation,
    width: raw.width,
    length: Math.hypot(dn, de),
    heading: (Math.atan2(de, dn) + 2 * Math.PI) % (2 * Math.PI),
    displaced: raw.displaced,
    undulation: raw.undulation,
  };
}

export const AIRPORTS: readonly Airport[] = RAW_AIRPORTS.map((airport) => ({
  icao: airport.icao,
  name: airport.name,
  lat: airport.lat * DEG,
  lon: airport.lon * DEG,
  elevation: airport.elevation,
  runways: airport.runways.map(runway),
}));

/** Finds by ICAO code first, then by a case-insensitive name fragment. */
export function findAirport(query: string): Airport | undefined {
  const text = query.trim().toUpperCase();
  if (!text) return undefined;
  return (
    AIRPORTS.find((airport) => airport.icao === text) ??
    AIRPORTS.find((airport) => airport.name.toUpperCase().includes(text))
  );
}

/** Point on the extended centreline `distance` metres before the threshold, on a three-degree path; altitude is ellipsoidal. */
export function approachPoint(end: Runway, distance: number): Geodetic {
  const [north, east] = metresPerRadian(end.lat),
    displaced = end.displaced ?? 0,
    back = distance - displaced;
  const dn = -back * Math.cos(end.heading),
    de = -back * Math.sin(end.heading);
  const threshold = end.elevation + (end.endElevation - end.elevation) * (displaced / end.length);
  return {
    lat: end.lat + dn / north,
    lon: end.lon + de / east,
    altitude: threshold + distance * Math.tan(GLIDE_SLOPE) + (end.undulation ?? 0),
  };
}
