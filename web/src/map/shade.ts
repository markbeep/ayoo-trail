// Sun shade overlay's maths (ADR 0159): sun position and the day's steps. Pure, so
// node --test can run it.

/** `t` epoch ms; radians, `az` clockwise from north, `el` above the horizon. */
export interface Sun { t: number; az: number; el: number }

export const STEP_MIN = 10;

const RAD = Math.PI / 180, DAY_MS = 86_400_000, OBLIQUITY = 23.4397 * RAD;

/** Low-precision solar formulas (the SunCalc set); degrees in, radians out. */
export function sunPosition(t: number, lat: number, lon: number): { az: number; el: number } {
  const d = t / DAY_MS - 10957.5; // days since J2000 (2000-01-01 12:00 UTC)
  const M = (357.5291 + 0.98560028 * d) * RAD;
  const C = (1.9148 * Math.sin(M) + 0.02 * Math.sin(2 * M) + 0.0003 * Math.sin(3 * M)) * RAD;
  const L = M + C + (102.9372 + 180) * RAD;
  const dec = Math.asin(Math.sin(L) * Math.sin(OBLIQUITY)), ra = Math.atan2(Math.sin(L) * Math.cos(OBLIQUITY), Math.cos(L));
  const H = (280.16 + 360.9856235 * d + lon) * RAD - ra, phi = lat * RAD;
  const el = Math.asin(Math.sin(phi) * Math.sin(dec) + Math.cos(phi) * Math.cos(dec) * Math.cos(H));
  const az = Math.PI + Math.atan2(Math.sin(H), Math.cos(H) * Math.sin(phi) - Math.tan(dec) * Math.cos(phi));
  return { az, el };
}

/** The `STEP_MIN` marks of the UTC day `day` with the sun above the horizon, in time order. */
export function daySteps(day: string, lat: number, lon: number): Sun[] {
  // shortcut: the UTC day holds the whole daylight only near Europe's longitudes, use the local day when a country far from them is added
  const start = Date.parse(day + "T00:00:00Z"), out: Sun[] = [];
  for (let t = start; t < start + DAY_MS; t += STEP_MIN * 60_000) {
    const { az, el } = sunPosition(t, lat, lon);
    if (el > 0) out.push({ t, az, el });
  }
  return out;
}

/** `YYYY-MM-DD` and a real date. */
export const validDay = (s: string) => /^\d{4}-\d{2}-\d{2}$/.test(s) && !isNaN(Date.parse(s)) && new Date(s).toISOString().startsWith(s);

const ZONE = "Europe/Zurich";
const DATE = new Intl.DateTimeFormat("en-CA", { timeZone: ZONE, year: "numeric", month: "2-digit", day: "2-digit" });
const CLOCK = new Intl.DateTimeFormat("en-GB", { timeZone: ZONE, hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** Today's date in Zurich, `YYYY-MM-DD`. */
export const todayCET = () => DATE.format(Date.now());

/** `HH:MM` in Zurich. */
export const clock = (t: number) => CLOCK.format(t);
