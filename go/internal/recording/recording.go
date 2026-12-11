// Package recording keeps what an application delivers while a test records it, for the
// notificationstest package.
package recording

import (
	"context"
	"sync"
)

// Toasts holds the toasts an application delivered while a test records them. Each application
// has one, in its services.
type Toasts struct {
	mu        sync.Mutex
	recording bool
	toasts    []map[string]any
}

// Start starts recording, and reports false when a test already records.
func (t *Toasts) Start() bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.recording {
		return false
	}
	t.recording = true

	return true
}

// Add records a toast as the frontend receives it, while a test records.
func (t *Toasts) Add(toast map[string]any) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.recording {
		t.toasts = append(t.toasts, toast)
	}
}

// List returns the recorded toasts in delivery order.
func (t *Toasts) List() []map[string]any {
	t.mu.Lock()
	defer t.mu.Unlock()

	return append([]map[string]any(nil), t.toasts...)
}

// Inbox reads the notifications of a user. Each application has one, in its services.
type Inbox struct {
	// Items returns every personal notification of the user, newest first, in every context,
	// including archived and snoozed ones, as the frontend receives them.
	Items func(ctx context.Context, user any) ([]map[string]any, error)
}
