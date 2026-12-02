# Weather comes from the DWD through Bright Sky

- Status: accepted
- Date: 2026-12-02
- Trace: omp session 01a235e6-5797-72c4-bbbb-bcc695c970e3

## Context

The owner wants each upcoming event to show its weather from a trustworthy source in Germany: an icon
on the grid, and in the event panel the temperature, how it feels and the precipitation (chance or
amount, a setting). caldr has no server and no account, so the service must need no key, and it must
answer by coordinates, since that is what a place picked from location search holds. Tests and `just check`
must never reach a public service.

## Options

- **Bright Sky (`api.brightsky.dev`)**: free and open source, no key. It serves the DWD's
  (Deutscher Wetterdienst's) open data as JSON: MOSMIX forecasts hourly for 10 days, by latitude and
  longitude, worldwide but densest in Germany. It returns an icon, temperature, wind, dew point,
  precipitation and its probability. Run by one maintainer, so outages are out of our hands.
- **The DWD's open data server directly**: the same forecasts, but as zipped KML per station. caldr
  would need the station list and a nearest-station search, and would download every station's file
  to read one. That is a lot of work to remove one intermediary.
- **Open-Meteo's DWD ICON endpoint**: the same data, plus apparent temperature, but served by a Swiss
  company, and its free tier is for non-commercial use only.
- **Commercial APIs (OpenWeather, Tomorrow.io, …)**: a key that would ship inside the APK, an account,
  and no German source.

## Decision

Bright Sky. Rust asks it once per place (coordinates to 0.01°) for the next 10 days, every request
for a place at the same time, and keeps each answer for an hour. The frontend's weather subscription
asks Rust when a grid shows, after each save, and every 30 minutes while it stays on screen. The grid
never waits for the weather. If Bright Sky cannot be reached, events show no weather.

Bright Sky gives no "feels like" temperature, so caldr computes one in `caldr-core`: the wind chill at
10 °C or below in wind over 4.8 km/h, the heat index from 27 °C (humidity from the dew point), and the
air temperature in between. These are the published US and Canadian formulas. The DWD's own *gefühlte
Temperatur* needs a body heat-balance model that Bright Sky does not provide data for.

An event's weather covers its hours: for a timed event, from the hour it starts in to its end; for an
all-day event, 08:00 to 20:00 on each of its days. Over those hours it shows the worst sky, the range
of temperatures, the highest chance of precipitation or the total amount. An event whose place has
no coordinates uses this device's default place, a device setting like the maps choice. Events that are
over, or that start beyond the forecast's 10 days, show nothing.

## Consequences

Requests leave the device with coordinates and a time range only. These are the event's place or the
default place, so the service learns where upcoming events are, roughly. Using another Bright Sky
instance, or a self-hosted one, only means changing a URL. If the public instance closes or limits
use, revisit. The 10-day reach is MOSMIX's; a longer outlook would need another source and other
accuracy.
