import { standardWeather, type Weather } from '../physics/types';
import { isa } from '../physics/atmosphere';
export interface MetarObservation {
  station: string;
  raw: string;
  observedAt: string | null;
  fetchedAt: string;
  stale: boolean;
  weather: Weather;
  dewpoint: number | null;
}
export function parseMetar(
  raw: string,
  base: Weather = standardWeather(),
  now = new Date(),
  stationElevationMsl = 0,
): MetarObservation {
  const text = raw.trim().toUpperCase();
  const station = text.match(/(?:^|\s)([A-Z][A-Z0-9]{3})(?=\s+\d{6}Z)/)?.[1];
  if (!station) throw new Error('METAR requires a station and DDHHMMZ observation time');
  const weather = { ...base },
    stamp = text.match(/\b(\d{2})(\d{2})(\d{2})Z\b/)!;
  let observation = new Date(
    Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), Number(stamp[1]), Number(stamp[2]), Number(stamp[3])),
  );
  if (observation.getTime() > now.getTime() + 24 * 3600000)
    observation = new Date(
      Date.UTC(
        now.getUTCFullYear(),
        now.getUTCMonth() - 1,
        Number(stamp[1]),
        Number(stamp[2]),
        Number(stamp[3]),
      ),
    );
  const wind = text.match(/\b(\d{3}|VRB)(\d{2,3})(?:G(\d{2,3}))?(KT|MPS)\b/);
  if (wind) {
    const factor = wind[4] === 'KT' ? 0.514444 : 1;
    weather.windDirection = wind[1] === 'VRB' ? base.windDirection : Number(wind[1]);
    weather.windSpeed = Number(wind[2]) * factor;
    weather.gust = Number(wind[3] ?? wind[2]) * factor;
    weather.turbulence = Math.min(1, Math.max(0, weather.gust - weather.windSpeed) / 12);
  }
  const q = text.match(/\bQ(\d{4})\b/),
    a = text.match(/\bA(\d{4})\b/);
  if (q) weather.qnh = Number(q[1]);
  else if (a) weather.qnh = (Number(a[1]) / 100) * 33.8638867;
  const temperature = text.match(/\b(M?\d{2})\/(M?\d{2}|\/\/)\b/);
  const decode = (v: string) => Number(v.replace('M', '-'));
  if (temperature)
    weather.temperatureDelta = decode(temperature[1]) + 273.15 - isa(stationElevationMsl).temperature;
  const sm = text.match(/\b(?:(\d+)\s+)?(P?\d+(?:\/\d+)?)SM\b/);
  if (sm) {
    const value = sm[2].replace('P', ''),
      parts = value.split('/');
    weather.visibility =
      (Number(sm[1] ?? 0) + (parts.length === 2 ? Number(parts[0]) / Number(parts[1]) : Number(value))) *
      1609.344;
  } else {
    const visibility = text
      .match(/\s(\d{4})(?=\s)/g)
      ?.map((v) => Number(v.trim()))
      .find((v) => v <= 9999);
    if (visibility !== undefined) weather.visibility = visibility === 9999 ? 50000 : visibility;
  }
  weather.cloudCoverage = 0;
  weather.cloudBase = 3000;
  for (const match of text.matchAll(/\b(FEW|SCT|BKN|OVC|VV)(\d{3})\b/g)) {
    const coverage = ({ FEW: 0.2, SCT: 0.45, BKN: 0.75, OVC: 1, VV: 1 } as const)[match[1] as 'FEW'];
    weather.cloudCoverage = Math.max(weather.cloudCoverage, coverage);
    weather.cloudBase = Math.min(weather.cloudBase, Number(match[2]) * 100 * 0.3048);
  }
  if (text.includes('CAVOK')) {
    weather.visibility = 50000;
    weather.cloudCoverage = 0;
  }
  return {
    station,
    raw: text,
    observedAt: observation.toISOString(),
    fetchedAt: now.toISOString(),
    stale: now.getTime() - observation.getTime() > 90 * 60000,
    weather,
    dewpoint: temperature && temperature[2] !== '//' ? decode(temperature[2]) : null,
  };
}
