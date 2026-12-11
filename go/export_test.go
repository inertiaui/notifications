package notifications

import (
	"context"
	"time"
)

// SetDigestLease changes how long a run of the digest command of ctx's application claims a
// batch, so a test can outlast a lease.
func SetDigestLease(ctx context.Context, lease time.Duration) {
	centerOf(ctx).digestLease = lease
}
