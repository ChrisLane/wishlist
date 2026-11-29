# Wishlist: Product and UI design brief

## Brief for Claude Designer

Design a coherent, responsive UI for **Wishlist**, a self-hosted gift-wishlist app. The current interface is functional but feels like a collection of plain forms. The most urgent problem is the wishlist editor: every item renders its entire edit form, so a list with several items becomes a long wall of fields and buttons.

Create polished, practical designs for the key screens and flows below. Prioritize clarity, quick scanning, low-friction editing, and trustworthy handling of private account/recovery information. Provide desktop and mobile layouts, important interaction states, and a small reusable component system. Do not assume that the product needs a client-side single-page app; focus on user experience rather than implementation architecture.

## Product summary

Wishlist lets an owner create one or more wishlists, add gift ideas, and share a link with friends and family. Visitors can claim some or all of an item’s requested quantity so others can avoid buying the same thing. Owners must not be shown who claimed items or how many have been claimed.

The product uses passkeys for username-less sign-in. A recovery account name and one-time recovery codes are shown at account creation and must be saved together. Recovery codes are not a routine logged-in action. The app is self-hosted, has no email service, and should feel welcoming to non-technical gift-givers.

## Users and needs

### Wishlist owner
- Create and manage multiple wishlists.
- Quickly add, review, and edit gift ideas without being overwhelmed by forms.
- Share a wishlist and understand whether it is public/unlisted or password-protected.
- Manage passkeys and account recovery without confusing recovery with normal account use.
- Preserve privacy: do not reveal gift claim activity to the owner.

### Gift recipient / visitor
- Open a shared link and understand whose list it is for and what gifts are available.
- See useful gift details (description, price, product link, remaining/requested quantity).
- Claim an available quantity with confidence and receive clear confirmation and a private management link.
- Avoid accidentally claiming more than is available.

## Product principles
1. **Scannable before editable:** show concise summaries by default; reveal detailed controls only when needed.
2. **One obvious next action:** make creating a list, adding an item, sharing, and claiming easy to find.
3. **Privacy by design:** never expose claim identities or owner-visible claim counts; avoid wording that implies the owner can see them.
4. **Safe destructive actions:** visually distinguish deletion and require deliberate confirmation.
5. **Responsive and accessible:** mobile-first behavior, semantic headings and controls, keyboard support, visible focus, adequate contrast, and touch-sized targets.
6. **Warm and practical:** feel personal and gift-oriented without looking childish or overly decorative.

## Current design problems to address
- The visual system is mostly browser-default form layouts with a narrow, centered column.
- Very large headings consume useful space in task-oriented account screens.
- On the wishlist edit page, every item displays fields for name, description, quantity, price, currency, URL, ordering, plus separate save/remove actions. This makes each item take up a large portion of the screen.
- Share, settings, adding items, and deletion compete with the item list instead of forming a clear page hierarchy.
- Wishlist overview cards communicate little beyond title and item count.
- Recovery information is security-critical but needs to be presented at the moment codes are issued, together, with clear save/print/copy guidance. Recovery itself belongs on the signed-out sign-in/recovery path, not as an action on the normal account dashboard.

## Screens and flows to design

### 1. Account dashboard
- Friendly greeting and clear navigation to “My wishlists” and “Passkeys”.
- Useful empty state for a new account, with a prominent create-wishlist action.
- For returning users, show wishlist summaries and a clear route to open/manage each.
- Account deletion is a destructive, secondary action and should not dominate the page.
- Do not add a logged-in “use recovery code” action.

### 2. Wishlist overview
- List or card layout that makes multiple lists easy to scan.
- Each summary should show title, short description if available, item count, and a clear manage/open action.
- Make “Create wishlist” easy to find without letting its form dominate the overview.
- Include a helpful empty state.

### 3. Wishlist editor (highest priority)
- Establish a clear page header with list title, concise description, breadcrumb/back navigation, and a prominent share action.
- Present settings as a secondary, collapsible or dedicated editing surface, not a large always-visible form.
- Render items as compact cards or rows showing the most useful details at a glance: item name, optional price, requested quantity, and whether availability is unlimited.
- Keep item details collapsed by default. An explicit “Edit” action should reveal a focused edit surface (inline expansion, side panel, dialog, or separate page—choose and explain the strongest option).
- Editing should group primary fields (name, description, quantity) separately from optional fields (price/currency, product URL, unlimited availability).
- Make save/cancel actions clear. Preserve user input on validation errors.
- Support item removal with a deliberate confirmation and clear destructive styling.
- Make ordering understandable and usable. Prefer simple move up/down or drag-and-drop only if it remains accessible; avoid exposing raw numeric sort order as the primary interaction.
- Keep “Add item” visible and easy to reach. The add flow should not force the user to scroll through every existing item.
- On mobile, avoid wide tables and avoid requiring side-by-side precision controls.
- Do not surface claim counts or claim identities to the owner.

### 4. Shared wishlist (visitor view)
- Present a warm, readable list with title and description.
- Gift cards should prioritize item name, relevant description, optional price, product link, and availability.
- Clearly distinguish “Available”, limited remaining quantity, and fully claimed.
- A visitor should be able to select a quantity and claim an item without confusion.
- Show clear success/error states, including confirmation and the private claim-management link where appropriate.
- Include a password gate state for protected lists.
- Owner preview should not expose claim details.

### 5. Sign in, registration, and recovery
- Registration asks for display name and passkey name; it does not ask for an account name.
- Sign in is username-less and passkey-first.
- After registration, show the generated recovery account name **together with** all one-time recovery codes. Explain that both should be saved together, that codes are shown only once, and how they are used. Make this view easy to preserve (for example, copy/print affordances) without making copy actions the only option.
- Recovery is a signed-out flow requiring account name plus one unused recovery code. It should clearly explain that each code works once and leads to registering a replacement passkey.
- Avoid legacy account-name passkey sign-in; it is intentionally unsupported.

### 6. Passkey management
- List registered passkeys with their names and useful dates/status if available.
- Make adding a passkey easy to find.
- Make removal understandable and safe, especially if removing the final passkey could lock out the user; explain available recovery options.

## Interaction and state requirements
Show designs for:
- Empty, populated, and many-item wishlist states.
- Item collapsed, editing, saving, validation error, and deletion confirmation states.
- Share-link copied/confirmation state.
- Public, password-protected, and password-entry states.
- Item claim available, quantity selected, successful claim, unavailable/fully claimed, and invalid quantity states.
- Registration recovery-code display and an explicit “I’ve saved these”/continue state if appropriate.
- Responsive navigation on narrow screens.

## Visual direction
- Use a calm, warm, trustworthy palette with restrained green accents and neutral surfaces.
- Favor compact typography and generous but purposeful spacing. Avoid oversized display headings on task-heavy pages.
- Use cards, dividers, badges, and icons sparingly to improve scanning, not as decoration.
- Keep destructive actions visibly distinct but not alarmist.
- Include a proposed type scale, color tokens, spacing rhythm, button styles, form controls, card patterns, and status badges.
- Provide realistic sample content rather than lorem ipsum (e.g. “Ceramic pour-over coffee set”, “A weekend bag”, quantities and optional prices).

## Constraints and non-goals
- The server currently renders HTML pages and uses small JavaScript enhancements for passkey ceremonies. Designs should work with progressively enhanced, form-based interactions and should not depend on a full client-side app.
- Do not add social accounts, email signup, comments, messaging, public profiles, analytics dashboards, or owner-visible gift claims.
- Do not change product security rules to make a design easier.
- Do not require users to enter an account name during registration or normal sign-in.

## Deliverables requested
1. High-fidelity desktop and mobile mockups for the wishlist editor, dashboard/overview, and shared wishlist.
2. Supporting designs for registration/recovery, sign-in, and passkey management.
3. A component library/design system with responsive and accessibility notes.
4. A short rationale for the item editing pattern and how it reduces page length and cognitive load.
5. A list of any product assumptions or open questions.

## Success criteria
- An owner can scan a wishlist with many items without seeing every field for every item.
- The primary “add item”, “edit item”, and “share” actions are easy to locate.
- A visitor can identify availability and complete a claim without needing instructions.
- Recovery account name and codes are unmistakably presented as a pair at the one-time issuance moment.
- The designs preserve privacy, work on mobile, and remain usable with keyboard and assistive technology.
