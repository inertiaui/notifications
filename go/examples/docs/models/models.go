// Package models holds the models that the docs examples query.
package models

import (
	"strconv"
	"time"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/mail"
)

type User struct {
	ID            int64     `json:"id"`
	Name          string    `json:"name"`
	Email         string    `json:"email"`
	Password      string    `json:"-"`
	AvatarURL     string    `json:"avatar_url"`
	IsAdmin       bool      `json:"is_admin"`
	Plan          string    `json:"plan"`
	TrialEndsAt   time.Time `json:"trial_ends_at"`
	CurrentTeamID *int64    `json:"current_team_id"`
	CreatedAt     time.Time `json:"created_at"`
	UpdatedAt     time.Time `json:"updated_at"`
}

func (u User) AuthIdentifier() string {
	return strconv.FormatInt(u.ID, 10)
}

func (u User) AuthPassword() string {
	return u.Password
}

func (u User) AuthRememberToken() string {
	return ""
}

// InboxRoute scopes the user's notification center to their current team.
func (u User) InboxRoute() notifications.Route {
	if u.CurrentTeamID == nil {
		return notifications.Route{}
	}

	return notifications.Route{Context: "team:" + strconv.FormatInt(*u.CurrentTeamID, 10)}
}

// MailAddress is where the user's mail goes, such as their digests.
func (u User) MailAddress() mail.Address {
	return mail.Address{Name: u.Name, Email: u.Email}
}

type Team struct {
	ID        int64     `json:"id"`
	Name      string    `json:"name"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Invoice struct {
	ID        int64     `json:"id"`
	UserID    int64     `json:"user_id"`
	TeamID    int64     `json:"team_id"`
	Number    string    `json:"number"`
	Email     string    `json:"email"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Comment struct {
	ID                int64     `json:"id"`
	AuthorID          int64     `json:"author_id"`
	AuthorName        string    `json:"author_name"`
	AuthorAvatar      string    `json:"author_avatar"`
	IssueID           int64     `json:"issue_id"`
	IssueNumber       int64     `json:"issue_number"`
	PullRequestID     int64     `json:"pull_request_id"`
	PullRequestNumber int64     `json:"pull_request_number"`
	Excerpt           string    `json:"excerpt"`
	CreatedAt         time.Time `json:"created_at"`
	UpdatedAt         time.Time `json:"updated_at"`
}

type Reply struct {
	ID               int64     `json:"id"`
	AuthorName       string    `json:"author_name"`
	DiscussionID     int64     `json:"discussion_id"`
	DiscussionTitle  string    `json:"discussion_title"`
	MentionedUserIDs []int64   `json:"mentioned_user_ids"`
	CreatedAt        time.Time `json:"created_at"`
	UpdatedAt        time.Time `json:"updated_at"`
}

type Expense struct {
	ID          int64     `json:"id"`
	Number      string    `json:"number"`
	SubmitterID int64     `json:"submitter_id"`
	CreatedAt   time.Time `json:"created_at"`
	UpdatedAt   time.Time `json:"updated_at"`
}

type Build struct {
	ID        int64     `json:"id"`
	Number    string    `json:"number"`
	Duration  int64     `json:"duration"`
	AuthorID  int64     `json:"author_id"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Export struct {
	ID        int64     `json:"id"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Import struct {
	ID        int64     `json:"id"`
	Processed int64     `json:"processed"`
	Total     int64     `json:"total"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Message struct {
	ID        int64     `json:"id"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Post struct {
	ID        int64     `json:"id"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}
