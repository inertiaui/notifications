package recording

import "context"

// Digests reads the notifications held for a user's digests. Each application has one, in its
// services.
type Digests struct {
	// Held returns the notifications held for the user, oldest first, as the frontend receives
	// them, with the time their digest goes out in "sendAt" and the channels that hold them in
	// "channels".
	Held func(ctx context.Context, user any) ([]map[string]any, error)
}
