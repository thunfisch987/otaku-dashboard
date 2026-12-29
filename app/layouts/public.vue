<template>
	<div class="flex min-h-screen flex-col">
		<!-- Minimal public layout for customer pages. Operator chrome
		     (navigation, operator footer, shortcuts) must stay out of here;
		     only the public privacy notice lives below. -->
		<main class="flex-1">
			<slot />
		</main>
		<footer
			class="border-t border-default px-4 py-4 text-xs leading-5 text-muted sm:px-6"
		>
			<details
				open
				class="mx-auto max-w-3xl"
			>
				<summary
					class="cursor-pointer font-medium text-default select-none"
				>
					Privacy and data
				</summary>
				<div class="mt-3 space-y-3">
					<p>
						<strong class="text-default">Preorder orders:</strong>
						submitting an order stores your first and last name,
						whether you are a helper, your ordered items and
						quantities, and a random submission attempt token in
						Convex. Organizers use this to prepare and hand over
						orders. To limit repeated submissions (8 per form within
						10 minutes), the server computes a SHA-256 hash of your
						request IP address from Convex's request metadata and
						stores that hash with the form's rate-limit window
						record (<code>preorderFormSubmissionWindows</code>),
						along with the window start time and submission count;
						the raw IP address is not stored there, and a shared
						placeholder is used when no IP address is available.
						Order records are kept until an organizer removes them,
						and rate-limit window records have no automatic deletion
						configured.
					</p>
					<p>
						<strong class="text-default">Operator data:</strong>
						operator accounts store name, email, profile image URL,
						sign-in sessions, and passkey metadata. The server
						caches the Google profile image in Convex file storage,
						and the interface shows that cached copy or initials.
						Sales records include the operator name, sale time, and
						items sold. Inventory records store product details
						entered by operators (such as name, price, supply cost,
						supplier, category, and stock) and update times;
						preorder records store form details entered by operators
						and submitted orders with timestamps; inventory and
						preorder records do not record which operator made each
						change. Account and event records have no automatic
						retention period and are kept while needed for event
						operations.
					</p>
					<p>
						<strong class="text-default">
							Cookies and browser storage:
						</strong>
					</p>
					<ul class="list-disc space-y-1 pl-5">
						<li>
							<code>better-auth.session_token</code> session
							cookies (with a <code>__Secure-</code> prefix on
							HTTPS) keep operators signed in until sign-out or
							session expiry (7 days by default).
						</li>
						<li>
							The <code>better-auth.convex_jwt</code> cookie (also
							prefixed with <code>__Secure-</code> on HTTPS)
							authenticates Convex API requests for signed-in
							operators; it expires after 15 minutes, is refreshed
							while the session is active, and is cleared on
							sign-out or a new sign-in. Temporary sign-in cookies
							expire after up to 10 minutes.
						</li>
						<li>
							<code>otaku-theme</code> and
							<code>otaku-primary</code> cookies remember theme
							and primary-color choices for one year.
						</li>
						<li>
							<code>nuxt-color-mode</code> in local storage
							remembers the light/dark choice until cleared.
						</li>
						<li>
							<code>pos-category-chip-mode</code> cookie remembers
							the POS category chip choice for one year.
						</li>
						<li>
							An
							<code
								>otaku-preorder-attempt:&lt;form-slug&gt;</code
							>
							entry in sessionStorage keeps the current preorder
							attempt's random submission token and an order
							signature (your first and last name, helper answer,
							and ordered product IDs and quantities) so an
							unchanged retry after a reload is sent as the same
							order instead of creating a duplicate. It is removed
							after a successful submission or when you start a
							new order, and it disappears when the tab closes.
						</li>
						<li>
							<code>pos-checkout-token</code> in localStorage ties
							an interrupted checkout to the same sale so a retry
							is not recorded twice. It stores a random checkout
							ID, the cart signature (product IDs, quantities, and
							helper flag), and product names and quantities. It
							has no expiry and stays across reloads and browser
							restarts until the checkout is confirmed, rejected
							by the server, or explicitly discarded, or until you
							clear site data.
						</li>
					</ul>
					<p>
						Convex provides the database, authentication, and file
						storage; Vercel hosts the web app; Google is used when
						Google sign-in is enabled. The app does not make
						decisions about people solely by automated processing or
						profiling.
					</p>
				</div>
			</details>
		</footer>
	</div>
</template>
