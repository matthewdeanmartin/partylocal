// Which data the companion site shows. The demo build replaces this file
// with mode.demo.ts (angular.json, configuration "demo").
export const MODE: 'live' | 'demo' = 'live';

/**
 * Where the board publishes (spec/05-companion-site.md#two-places). The
 * page says so in a meta tag, which `make site DATA=` sets.
 */
export const DATA_BASE = document.querySelector<HTMLMetaElement>('meta[name="party-data"]')?.content || '../party-data/';
