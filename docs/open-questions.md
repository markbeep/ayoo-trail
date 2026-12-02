# Open questions

Questions for the owner. When one is answered, record the decision as a new ADR in
`docs/adr/` and remove its row here.

| Q | Question | State |
|---|---|---|
| Q5 | Hosting and monthly cost ceiling for tiles + route computation | answered in part — personal, one image; no cost cap stated |
| Q10 | Licensing: OSM/ODbL, swisstopo, SLF, webcams/photos | answered in part — swisstopo OGD free incl. commercial with attribution, SLF CC BY 4.0, GTFS free with registration; Windy webcam caching terms, SchweizMobil (ASTRA) attribution, Waymarked Trails tile terms, Photon public-instance fair use, and Copernicus GLO-30 attribution text still to confirm |
| Q27 | Hikr.org reports on the map. No public API, so it means scraping (points or tracks) after checking hikr's terms and robots.txt | open — deferred by the owner, 2026-11-22 |
| Q30 | Should edit mode end when another loop is selected or new loops are found? Today it stays on (ADR 0011) | open |
| Q31 | On phones, should "Done" put the sheet back where it was before editing? Today it stays at peek (ADR 0011) | open |
| Q32 | Which GTFS feed(s) for Hungary's Travel time layer? Found 2026-12-01: (1) MÁV-Volán national bus, public, no registration, daily, `https://gtfs.kti.hu/public-gtfs/volanbusz_gtfs.zip` (101 MB, 2,797 intercity + 681 local routes, no trains); (2) BKK Budapest, public, `https://go.bkk.hu/api/static/v1/public-gtfs/budapest_gtfs.zip` (66 MB); (3) MÁV rail, free but only after registering a company name, address and phone at mavcsoport.hu/gtfs-igenybejelento, licence not stated. GYSEV (Sopron region rail) not found. `transit.bin` reads one feed today, so more than one needs a merge step. ADR 0025 ships `hu` without `transit.bin` | open |
| Q33 | Satellite base map outside CH (ADR 0022 keeps swisstopo SWISSIMAGE CH-only). Options found 2026-12-01, third-party sources, terms to confirm: Esri World Imagery (global, sharp; ArcGIS Location Platform key, ~2 M free tiles/month, then paid); EOX Sentinel-2 cloudless (Europe-wide/global, keyless, 10 m so too coarse to check a trail exists; 2016 mosaic CC BY 4.0, later years CC BY-NC-SA 4.0); MapTiler Satellite (key, free tier non-commercial only); Mapbox Satellite (key, free tier, terms unchecked); national orthophotos per German state or Hungary (open in some states, not checked). Is ayoo commercial, and which one? | open |
| Q25 | Generation speed target: low ms for ~20 km on 1–2 vCPU / ≤2 GB, cities too; 50–100 km may be slower. After ADR 0130, one thread, 15 km: Wattwil ~40 ms, Bichelsee ~30 ms, Geneva ~130 ms, Zürich HB ~190 ms (2–4× that with a climb target). Remaining idea: (4) bidirectional A* for the via-to-via legs. Hierarchies (CH/CCH) don't fit per-request weights and the 2 GB box | in progress — steps 1–3 done (ADR 0106, 0130); 4 open; 5 dropped |
