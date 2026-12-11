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

// Push is a push that a device would have received while a test recorded pushes.
type Push struct {
	// Owner is the key of the device's recipient.
	Owner string
	// Device is the ID of the device.
	Device int64
	// Payload is the payload that the device would have decrypted, as JSON.
	Payload []byte
}

// Pushes holds the pushes an application sent while a test records them, in place of sending
// them. Each application has one, in its services.
type Pushes struct {
	// Enabled reports whether the application sends Web Push.
	Enabled bool
	// Owner returns the key of a user's devices.
	Owner func(user any) (string, error)
	// Subscribe stores a device of the user that receives pushes, and returns its ID.
	Subscribe func(ctx context.Context, user any) (int64, error)

	mu        sync.Mutex
	recording bool
	pushes    []Push
}

// Start starts recording, and reports false when a test already records.
func (p *Pushes) Start() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.recording {
		return false
	}
	p.recording = true

	return true
}

// Recording reports whether a test records the pushes.
func (p *Pushes) Recording() bool {
	p.mu.Lock()
	defer p.mu.Unlock()

	return p.recording
}

// Add records a push to a device, while a test records.
func (p *Pushes) Add(owner string, device int64, payload []byte) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.recording {
		p.pushes = append(p.pushes, Push{Owner: owner, Device: device, Payload: payload})
	}
}

// List returns the recorded pushes in the order they were sent.
func (p *Pushes) List() []Push {
	p.mu.Lock()
	defer p.mu.Unlock()

	return append([]Push(nil), p.pushes...)
}

// Inbox reads the notifications of a user. Each application has one, in its services.
type Inbox struct {
	// Items returns every personal notification of the user, newest first, in every context,
	// including archived and snoozed ones, as the frontend receives them.
	Items func(ctx context.Context, user any) ([]map[string]any, error)
}
