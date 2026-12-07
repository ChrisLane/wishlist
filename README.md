# Wishlist

Self-hosted wishlists for sharing gift ideas and privately coordinating gifts.
Visitors can claim gifts without an account, while the owner stays surprised.
Sign-in uses passkeys; no email service or password database is needed.

## Try it locally

Requires Docker Compose:

```sh
cp .env.example .env
# Set POSTGRES_PASSWORD to a private random value (for example: openssl rand -hex 32)
docker volume create wishlist_postgres_data
docker volume create wishlist_wishlist_images
docker compose up --build
```

Open <http://localhost:3000>. The first person to register becomes the owner;
after that, registration needs an invite link from an existing account. Create
an account with a passkey and save the recovery codes shown during setup. Then create a wishlist and share its link.

## Screenshots

| Homepage | Wishlist editor |
| --- | --- |
| ![Wishlist homepage](docs/screenshots/homepage.png) | ![Wishlist editor](docs/screenshots/wishlist-editor.png) |

| Shared wishlist | Shared wishlist on mobile |
| --- | --- |
| ![Shared wishlist](docs/screenshots/shared-wishlist.png) | ![Shared wishlist on mobile](docs/screenshots/shared-wishlist-mobile.png) |

## Features

- Multiple wishlists with unlisted links or optional password protection
- Gift ideas with prices, quantities, product links, and optional photos
- Private, quantity-aware claims visitors can manage in their browser
- Passkey sign-in, recovery codes, and account/passkey management

## Self-hosting

See the [deployment guide](docs/DEPLOYMENT.md) for production configuration,
backups, and restore instructions.

## Contributing

See [development and testing](docs/DEVELOPMENT.md) for setup, checks, and the
disposable test workflows.
