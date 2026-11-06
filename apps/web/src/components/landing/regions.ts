/**
 * Where Ryokai runs, and where it reaches from there.
 *
 * Accra is the region. Everything else in this list is a place traffic comes from,
 * named by its airport code because that is the shortest honest way to write a city
 * on a four-character chip. The globe draws an arc from Accra to each one.
 */

export interface Region {
  /** Airport code, which doubles as the chip's mark. */
  readonly mark: string;
  readonly country: string;
  readonly city: string;
  readonly lat: number;
  readonly lon: number;
  /** Chip offset from the projected point, in CSS pixels. */
  readonly offset: readonly [number, number];
}

/** The one region that runs your application. */
export const HOME = {
  mark: "ACCRA",
  detail: "region 1",
  lat: 5.6,
  lon: -0.19,
  offset: [-6, -46] as const,
};

export const REGIONS: readonly Region[] = [
  { mark: "LOS", country: "NG", city: "Lagos", lat: 6.52, lon: 3.38, offset: [96, 40] },
  { mark: "NBO", country: "KE", city: "Nairobi", lat: -1.29, lon: 36.82, offset: [84, 20] },
  { mark: "JNB", country: "ZA", city: "Johannesburg", lat: -26.2, lon: 28.05, offset: [78, 50] },
  { mark: "LHR", country: "GB", city: "London", lat: 51.5, lon: -0.13, offset: [-108, -26] },
  { mark: "FRA", country: "DE", city: "Frankfurt", lat: 50.11, lon: 8.68, offset: [88, -34] },
  { mark: "JFK", country: "US", city: "New York", lat: 40.71, lon: -74.01, offset: [-112, -8] },
  { mark: "GRU", country: "BR", city: "Sao Paulo", lat: -23.55, lon: -46.63, offset: [-110, 36] },
  { mark: "SIN", country: "SG", city: "Singapore", lat: 1.35, lon: 103.82, offset: [86, 30] },
];
