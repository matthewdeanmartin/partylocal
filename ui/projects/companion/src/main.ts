import { bootstrapApplication } from '@angular/platform-browser';
import { provideBrowserGlobalErrorListeners, provideZonelessChangeDetection } from '@angular/core';
import { provideRouter, Routes, withComponentInputBinding, withHashLocation } from '@angular/router';
import { App, EventPage, GroupPage, Landing } from './app/app';
import { LinkPage } from './app/answer';

// Hash routing: a static host needs no fallback to index.html, and a personal
// link stays in the fragment, which browsers never send.
const routes: Routes = [
  { path: '', component: Landing, title: 'party' },
  { path: 'group/:ref', component: GroupPage, title: 'Group · party' },
  { path: 'event/:id', component: EventPage, title: 'Event · party' },
  { path: 'k/:link', component: LinkPage, title: 'party' },
  { path: 'k/:link/:event', component: LinkPage, title: 'party' },
  { path: '**', redirectTo: '' },
];

bootstrapApplication(App, {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideZonelessChangeDetection(),
    provideRouter(routes, withHashLocation(), withComponentInputBinding()),
  ],
}).catch((err) => console.error(err));
