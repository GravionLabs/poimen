# Launch plan

> Draft for the owner (#2023).
> The owner publishes every text under their own name; agents never post.
> The owner records links and results here after each step (#2025).

## Before anything: the release

**Publish the first stable release after v0.62.0 that contains all of the following, and check it on the live site.**
GitVersion names it when `release.yml` runs; expect v0.63.0 unless another release comes first.
Write its tag here: `v_____`.

The site deploys only on a push to `main` (`.github/workflows/pages.yml`), so nothing below is visible until that release PR is merged.

| Needed | Issue | How to check |
| :-- | :-- | :-- |
| Short README | #2016 (merged on `release/next`) | The repository page opens with the window picture and "Why poimen" |
| Comparison page | #2018 (merged on `release/next`) | <https://gravionlabs.github.io/poimen/guide/compare> loads; its check date is under three months old, else check the cells again |
| App tour video | #2012, #2014 | The home page plays it, not only its poster |
| Console video | #2013, #2014 | The console video is on the site |
| AUR package | #2020, #2021 | `yay -S poimen-bin` installs the release; else drop the AUR line from every text |
| Repository topics, description, social preview | #2017 | The link preview of the repository shows the picture |
| Lists submitted | #2024 | `lists.md` shows the state |

If a video is not on the site, remove it from the Product Hunt gallery and the "demo videos" line of every text, or wait.

## Order and days

Times are for the main audience in the US.
The dates assume the release is out by early January 2027 and avoid the holidays; move the whole plan by whole weeks if it is later, keeping the weekdays.

| Step | Day | Suggested date | Channel | Text |
| --: | :-- | :-- | :-- | :-- |
| 1 | Monday to Tuesday of week 1 | 2027-01-04 to 2027-01-05 | Awesome lists, AlternativeTo, mails to roundup authors | `lists.md` (#2024) |
| 2 | Tuesday of week 2, 8:00 to 10:00 US Eastern | 2027-01-12 | Blog post, then Show HN | `blog-terminals-survive-restarts.md`, `show-hn.md` |
| 3 | Tuesday of week 3, at 00:01 US Pacific (Product Hunt's day starts then) | 2027-01-19 | Product Hunt | `product-hunt.md` |
| 4 | Thursday of week 3 | 2027-01-21 | r/ClaudeAI | `reddit.md` |
| 5 | Tuesday of week 4 | 2027-01-26 | r/ChatGPTCoding | `reddit.md` |
| 6 | Tuesday of week 5 | 2027-02-02 | Record results | this file |

Why this order:

- **Lists first**, so poimen is findable when people search for it after Show HN, and list maintainers have time to merge.
- **Blog post with Show HN.** The blog post goes live first, on the owner's blog; Show HN links the **site**, because the [Show HN guidelines](https://news.ycombinator.com/showhn.html) count blog posts as off topic, and the first comment links the blog post.
- **Product Hunt a week later**, with the comments of Show HN worked into the texts.
- **Reddit after**, one subreddit at a time, two days or more apart, so the same text does not appear twice in a day.

## Checklist per step

Before every post:

- [ ] The release is out and the site shows it (see above).
- [ ] Every link of the text opens; the blog URL is filled in (`<BLOG-URL>` in `show-hn.md`).
- [ ] Every new claim is in the guide or the comparison page.
- [ ] Owner has a few hours to answer comments the same day.
- [ ] Nobody is asked to upvote, on any channel.

Show HN:

- [ ] Title under 80 characters, starts with "Show HN".
- [ ] First comment posted right after the submission.

Product Hunt:

- [ ] Posting access of the owner's account checked a week ahead.
- [ ] Gallery images at 1270×760, logo at 240×240, video linked.
- [ ] Launch scheduled (reviewed by Product Hunt) at least two days ahead.

Reddit:

- [ ] Rules of the subreddit read and the table in `reddit.md` filled in, with the date.
- [ ] Flair set; the post follows any self-promotion thread or ratio rule.

## Results

Fill in a week after each post; the summary a week after the last one (#2025).

| Step | Link | Date posted | Points or upvotes | Comments | Notes |
| --: | :-- | :-- | :-- | :-- | :-- |
| 2 | Blog | | | | |
| 2 | Show HN | | | | |
| 3 | Product Hunt | | | | |
| 4 | r/ClaudeAI | | | | |
| 5 | r/ChatGPTCoding | | | | |

| Measure | Before step 1 | A week after step 5 |
| :-- | :-- | :-- |
| GitHub stars | | |
| Downloads of the launch release | | |
| Site visitors per week, if measured | | |
