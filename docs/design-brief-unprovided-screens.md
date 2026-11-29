# Design brief: screens without supplied mockups

Create a small, coherent set of responsive designs for the Wishlist screens that
do not have reference mockups yet. Match the existing Wishlist design direction:
warm, calm, trustworthy, practical, and gift-oriented. Reuse the supplied
Wishlist design system rather than creating a competing visual language.

## Product context

Wishlist is a self-hosted service for creating and sharing gift lists. Owners
use passkeys to sign in. Visitors can claim requested quantities without making
an account. Claims are private: an owner must never be shown who claimed an item
or how many people claimed it. The application is server-rendered, with small
JavaScript enhancements; designs must work with ordinary links and forms.

## Screens to design

### 1. Public homepage / welcome screen

Design the first page someone sees at `/`.

**Purpose**
- Explain the service in a few seconds to a first-time visitor.
- Give account creators and returning users clear next steps.
- Set expectations that shared lists are link-based and claims are private.

**Include**
- A clear product name/identity and a concise, friendly headline.
- A short explanation of creating a wishlist, adding gift ideas, and sharing it.
- A primary “Create an account” action and a distinct “Sign in” action.
- A brief trust/privacy statement: visitors can claim gifts, and owners do not
  see claim activity.
- Optional lightweight example or visual showing a gift idea/list, provided it
  does not imply public profiles, social feeds, or owner-visible claim data.

**States and responsive behavior**
- Desktop and mobile layouts.
- Keep the first-time actions visible without scrolling on common phone sizes.
- Work for logged-out visitors; do not assume personalized content.

**Content constraints**
- No email signup, password creation, marketing claims, testimonials, or
  analytics/statistics unless explicitly provided.
- Do not imply that the site can recover an account by email.

### 2. Claim confirmation and inline claim management

Design the claim-related states on the shared wishlist page. Do not create a
dedicated “My claims” page. A visitor who has made a claim in this browser
should be able to return to the relevant wishlist and find a clear control to
manage their claim there.

**Purpose**
- Confirm what was claimed and the quantity.
- Make the browser’s remembered claim feature understandable without a
  disruptive cookie banner.
- Let the visitor review or release only their own claim(s) on this wishlist.

**Current product behavior**
- The visitor can claim a quantity on a shared wishlist and receives a private
  claim-management URL.
- The current implementation does not yet remember claims in a browser vault.
- Proposed behavior: after a successful claim, remember a random browser-vault
  credential in a first-party cookie and associate the claim with that vault.
  On a wishlist page, show a “Manage your claim” affordance only when that
  browser has a claim associated with that specific wishlist.
- The current product supports releasing a whole claim, not editing its
  quantity or transferring it. Do not design unsupported controls.
- Keep the private claim link as a fallback for returning from another device
  or after the browser cookie is cleared. Avoid making the fallback the main
  management experience.

**Include**
- A claim success state that confirms item and quantity, with a brief note that
  this browser can remember the claim for convenient management.
- A relevant-wishlist state with a “Manage your claim(s)” control or compact
  section, shown only when this browser has claim(s) on that list.
- A compact summary of the visitor’s own claimed item(s) and quantity. Do not
  show other visitors’ identities or claims as “mine.”
- A clearly secondary, destructive “Release claim” action for each claim, with
  deliberate confirmation and a completion state.
- An empty/no-matching-claims state in which the management affordance is
  absent; do not show a confusing empty claims panel to ordinary visitors.
- A short cookie explanation near the claim action or in an accessible privacy
  notice. Do not assume a cookie-consent banner is required or design one
  without a separate legal/product requirement.

**Security and privacy**
- The cookie is a functional, first-party browser credential, not an analytics
  or advertising identifier. It must not be readable by page JavaScript.
- A browser vault grants access to claims made in that browser. Make shared
  device implications understandable; do not imply account-level identity or
  cross-device synchronization.
- Do not expose claimant identity or claim counts to the wishlist owner. Show
  only the visitor’s own claims to that visitor.
- Keep the private claim link as a separate fallback credential. Do not put
  secrets in page titles, analytics, or share previews.
- Release controls are state-changing actions and must be protected against
  cross-site request forgery.

**States and responsive behavior**
- Desktop and mobile layouts.
- Successful claim confirmation, wishlist with matching saved claim(s), absent
  cookie/no matching claim, release confirmation, and released-claim state.
- Do not rely on hover-only controls.

### 3. Account route (`/account`) — clarification, not necessarily a new screen

The `/account` route currently renders the same wishlist dashboard as
`/account/wishlists`. It is an alias, not a distinct account-settings screen.
Do not invent a separate account page unless the product owner explicitly wants
one. If the design set needs to represent this route, show the dashboard as the
destination and note that `/account` redirects conceptually to “My wishlists.”

If a separate account/profile screen is proposed, mark it as a product
recommendation requiring approval. The app currently has no profile-editing,
email, avatar, or account-preferences features.

## Shared visual and accessibility requirements

- Reuse existing type, color, spacing, buttons, fields, cards, badges, and focus
  styles from the supplied design system.
- Include desktop and mobile mockups for the homepage and private claim page.
- Use semantic hierarchy, visible keyboard focus, accessible contrast, and
  touch-sized controls.
- Use realistic, concise UI copy rather than placeholder text.
- Keep the layouts suitable for server-rendered pages and progressive
  enhancement.
- Do not change security rules or imply capabilities the application does not
  have.

## Deliverables

1. High-fidelity desktop and mobile mockups for the public homepage.
2. High-fidelity desktop and mobile mockups for claim confirmation and inline
   claim management on the shared wishlist, including critical interaction
   states.
3. Reusable components/tokens needed by these screens, consistent with the
   existing Wishlist system.
4. Brief rationale for the browser-vault affordance, cookie explanation, and
   release confirmation.
5. A list of assumptions and any suggested product changes, clearly separated
   from designs of existing behavior.
