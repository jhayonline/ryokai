use leptos::prelude::*;

#[derive(Clone, Copy)]
struct Mark {
    title: &'static str,
    path: &'static str,
}

#[derive(Clone, Copy)]
struct Answer {
    question: &'static str,
    answer: &'static str,
    topic: &'static str,
    mark: Option<Mark>,
}

#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    company: &'static str,
    avatar: &'static str,
    stack_name: &'static str,
    stack_glyph: &'static str,
}

const PROFILES: [Profile; 12] = [
    Profile {
        name: "Ama Boateng",
        company: "BaobabWorks",
        avatar: "/assets/testimonial-avatars/profile-00.webp",
        stack_name: "Django",
        stack_glyph: "dj",
    },
    Profile {
        name: "Ravi Mehta",
        company: "NullForge",
        avatar: "/assets/testimonial-avatars/profile-01.webp",
        stack_name: "Rust",
        stack_glyph: "Rs",
    },
    Profile {
        name: "Elena Moreau",
        company: "CedarLoop",
        avatar: "/assets/testimonial-avatars/profile-02.webp",
        stack_name: "Next.js",
        stack_glyph: "N",
    },
    Profile {
        name: "Kojo Mensah",
        company: "CopperByte",
        avatar: "/assets/testimonial-avatars/profile-03.webp",
        stack_name: "Bun",
        stack_glyph: "B",
    },
    Profile {
        name: "Priya Nair",
        company: "OrbitStack",
        avatar: "/assets/testimonial-avatars/profile-04.webp",
        stack_name: "Node.js",
        stack_glyph: "JS",
    },
    Profile {
        name: "Luca Ferri",
        company: "Kiteframe",
        avatar: "/assets/testimonial-avatars/profile-05.webp",
        stack_name: "Go",
        stack_glyph: "Go",
    },
    Profile {
        name: "Kenji Sato",
        company: "NorthstarDev",
        avatar: "/assets/testimonial-avatars/profile-06.webp",
        stack_name: "Rails",
        stack_glyph: "Rb",
    },
    Profile {
        name: "Layla Haddad",
        company: "SunbirdLabs",
        avatar: "/assets/testimonial-avatars/profile-07.webp",
        stack_name: "Phoenix",
        stack_glyph: "Ph",
    },
    Profile {
        name: "Martin Weber",
        company: "QuarryCloud",
        avatar: "/assets/testimonial-avatars/profile-08.webp",
        stack_name: "Laravel",
        stack_glyph: "Lv",
    },
    Profile {
        name: "Mina Park",
        company: "PalmlineTech",
        avatar: "/assets/testimonial-avatars/profile-09.webp",
        stack_name: "Rust",
        stack_glyph: "Rs",
    },
    Profile {
        name: "Arjun Rao",
        company: "SignalNest",
        avatar: "/assets/testimonial-avatars/profile-10.webp",
        stack_name: "Django",
        stack_glyph: "dj",
    },
    Profile {
        name: "Nia Brooks",
        company: "MeridianBuild",
        avatar: "/assets/testimonial-avatars/profile-11.webp",
        stack_name: "FastAPI",
        stack_glyph: "Fa",
    },
];

const DJANGO: Mark = Mark {
    title: "Django",
    path: "M11.146 0h3.924v18.166c-2.013.382-3.491.535-5.096.535-4.791 0-7.288-2.166-7.288-6.32 0-4.002 2.65-6.6 6.753-6.6.637 0 1.121.05 1.707.203zm0 9.143a3.894 3.894 0 00-1.325-.204c-1.988 0-3.134 1.223-3.134 3.365 0 2.09 1.096 3.236 3.109 3.236.433 0 .79-.025 1.35-.102V9.142zM21.314 6.06v9.098c0 3.134-.229 4.638-.917 5.937-.637 1.249-1.478 2.039-3.211 2.905l-3.644-1.733c1.733-.815 2.574-1.53 3.109-2.625.561-1.121.739-2.421.739-5.835V6.059h3.924zM17.39.021h3.924v4.026H17.39z",
};

const BUN: Mark = Mark {
    title: "Bun",
    path: "M12 22.596c6.628 0 12-4.338 12-9.688 0-3.318-2.057-6.248-5.219-7.986-1.286-.715-2.297-1.357-3.139-1.89C14.058 2.025 13.08 1.404 12 1.404c-1.097 0-2.334.785-3.966 1.821a49.92 49.92 0 0 1-2.816 1.697C2.057 6.66 0 9.59 0 12.908c0 5.35 5.372 9.687 12 9.687v.001ZM10.599 4.715c.334-.759.503-1.58.498-2.409 0-.145.202-.187.23-.029.658 2.783-.902 4.162-2.057 4.624-.124.048-.199-.121-.103-.209a5.763 5.763 0 0 0 1.432-1.977Zm2.058-.102a5.82 5.82 0 0 0-.782-2.306v-.016c-.069-.123.086-.263.185-.172 1.962 2.111 1.307 4.067.556 5.051-.082.103-.23-.003-.189-.126a5.85 5.85 0 0 0 .23-2.431Zm1.776-.561a5.727 5.727 0 0 0-1.612-1.806v-.014c-.112-.085-.024-.274.114-.218 2.595 1.087 2.774 3.18 2.459 4.407a.116.116 0 0 1-.049.071.11.11 0 0 1-.153-.026.122.122 0 0 1-.022-.083 5.891 5.891 0 0 0-.737-2.331Zm-5.087.561c-.617.546-1.282.76-2.063 1-.117 0-.195-.078-.156-.181 1.752-.909 2.376-1.649 2.999-2.778 0 0 .155-.118.188.085 0 .304-.349 1.329-.968 1.874Zm4.945 11.237a2.957 2.957 0 0 1-.937 1.553c-.346.346-.8.565-1.286.62a2.178 2.178 0 0 1-1.327-.62 2.955 2.955 0 0 1-.925-1.553.244.244 0 0 1 .064-.198.234.234 0 0 1 .193-.069h3.965a.226.226 0 0 1 .19.07c.05.053.073.125.063.197Zm-5.458-2.176a1.862 1.862 0 0 1-2.384-.245 1.98 1.98 0 0 1-.233-2.447c.207-.319.503-.566.848-.713a1.84 1.84 0 0 1 1.092-.11c.366.075.703.261.967.531a1.98 1.98 0 0 1 .408 2.114 1.931 1.931 0 0 1-.698.869v.001Zm8.495.005a1.86 1.86 0 0 1-2.381-.253 1.964 1.964 0 0 1-.547-1.366c0-.384.11-.76.32-1.079.207-.319.503-.567.849-.713a1.844 1.844 0 0 1 1.093-.108c.367.076.704.262.968.534a1.98 1.98 0 0 1 .4 2.117 1.932 1.932 0 0 1-.702.868Z",
};

const ANSWERS: [Answer; 12] = [
    Answer {
        question: "Do I have to write a Dockerfile?",
        answer: "No, and there is no pipeline to maintain either. We read the repository and tell you what we found — a Django app gets Gunicorn and a port — and you approve that plan before anything runs.",
        topic: "Nothing to configure",
        mark: Some(DJANGO),
    },
    Answer {
        question: "What happens to the bill when nobody is using my app?",
        answer: "Compute stops the minute the last request does. The disk and the database do not — they keep charging at the storage rate. That is the whole catch and it is in the table above, not in a footnote.",
        topic: "Metered by the minute",
        mark: None,
    },
    Answer {
        question: "Can I pay without a card?",
        answer: "MTN MoMo, Telecel Cash or AT Money. The wallet is prepaid rather than a card on file, so the worst a bad month can cost you is what you put in it.",
        topic: "Paid in cedis",
        mark: None,
    },
    Answer {
        question: "Will it work with my stack?",
        answer: "Twelve frameworks are detected on sight, from Next.js and Bun to Django, Rails, Laravel, Go and Phoenix. If yours starts on a port we hand it, it runs.",
        topic: "Twelve frameworks",
        mark: Some(BUN),
    },
    Answer {
        question: "How long does the first request after a sleep wait?",
        answer: "We publish the measured figure and the number of wakes it came from. When there have not been enough wakes to mean anything, the table says that instead of guessing.",
        topic: "Measured, not claimed",
        mark: None,
    },
    Answer {
        question: "Where does my application actually run?",
        answer: "Accra. One region, close to your users, rather than a continent away with a CDN in front of it pretending otherwise.",
        topic: "accra-1",
        mark: None,
    },
    Answer {
        question: "What if a deploy breaks production?",
        answer: "Every release is an image we keep. Going back to the one that worked promotes something you already have instead of building it again and hoping.",
        topic: "Immutable releases",
        mark: None,
    },
    Answer {
        question: "Who do I talk to when something is wrong?",
        answer: "Somebody in Accra, in your timezone, who can read the same logs you can. We reply to the form below within two working days.",
        topic: "hello@ryokai.gh",
        mark: None,
    },
    Answer {
        question: "Can I review the deployment plan first?",
        answer: "Yes. Ryokai shows you what it detected, how the repository will build, which command will start it and which processes will run. Nothing begins until you approve that plan.",
        topic: "You stay in control",
        mark: None,
    },
    Answer {
        question: "How long can I keep my logs?",
        answer: "Thirty days. Build output and application logs stay available long enough to investigate a release without turning log retention into another service you have to configure.",
        topic: "30 days of logs",
        mark: None,
    },
    Answer {
        question: "Can my application run a worker too?",
        answer: "Yes. A web process and a worker can run from the same image, so a Django application with Gunicorn, Postgres and Celery does not need a separate deployment pipeline.",
        topic: "Multiple processes",
        mark: Some(DJANGO),
    },
    Answer {
        question: "What does Ryokai need from my application?",
        answer: "A process that listens on the port Ryokai provides. The framework detector handles the familiar setup; your application keeps its normal start command and environment variables.",
        topic: "A port and a process",
        mark: None,
    },
];

const ANSWER_COLUMNS: [&[usize]; 4] = [&[0, 1, 2], &[3, 4, 5], &[6, 7, 8], &[9, 10, 11]];
const COLUMN_OFFSETS: [&str; 4] = ["xl:pt-10", "xl:pt-0", "xl:pt-16", "xl:pt-6"];

fn answer_card(item: Answer, profile: Profile) -> impl IntoView {
    view! {
        <article
            class="group rounded-[1.4rem] border border-white/10 bg-[#272129] px-6 py-6 text-[#ddd7df] shadow-[0_18px_55px_rgba(0,0,0,0.16)] transition duration-300 hover:-translate-y-1 hover:border-[#b07a4a]/45 hover:bg-[#2d252f] sm:px-7 sm:py-7 motion-reduce:transform-none motion-reduce:transition-none"
            data-answer-card
            data-synthetic-profile
        >
            <header class="mb-6 flex items-center gap-4">
                <span class="relative size-12 shrink-0">
                    <img
                        class="size-12 rounded-full border border-white/15 object-cover shadow-inner"
                        src=profile.avatar
                        alt=""
                        width="48"
                        height="48"
                        loading="lazy"
                        decoding="async"
                    />
                    <span
                        class="absolute -bottom-1 -right-1 grid size-5 place-items-center rounded-full border-2 border-[#272129] bg-white text-[#272129] transition-colors group-hover:border-[#2d252f]"
                        role="img"
                        aria-label=profile.stack_name
                        data-stack-badge
                    >
                        {item.mark.map(|mark| view! {
                            <svg class="size-3" viewBox="0 0 24 24" aria-hidden="true" data-stack-mark=mark.title>
                                <path d=mark.path fill="currentColor"/>
                            </svg>
                        })}
                        {item.mark.is_none().then(|| view! {
                            <span class="font-[var(--font-mono)] text-[0.42rem] font-black leading-none" aria-hidden="true">
                                {profile.stack_glyph}
                            </span>
                        })}
                    </span>
                </span>

                <span class="min-w-0">
                    <strong class="block font-[var(--font-sans)] text-[1.05rem] font-bold leading-tight text-white">
                        {profile.name}
                    </strong>
                    <span class="mt-1 block truncate font-[var(--font-sans)] text-sm text-[#9f96a2]">
                        {format!("@{}", profile.company)}
                    </span>
                </span>
            </header>

            <h3 class="font-[var(--font-sans)] text-[1.18rem] font-semibold leading-snug text-white sm:text-[1.28rem]">
                {item.question}
            </h3>
            <p class="mt-4 font-[var(--font-sans)] text-[1rem] leading-[1.65] text-[#c8c0ca] sm:text-[1.05rem]">
                {item.answer}
            </p>
            <p class="mt-6 font-[var(--font-mono)] text-[0.68rem] uppercase tracking-[0.14em] text-[#b07a4a]">
                {item.topic}
            </p>
        </article>
    }
}

#[component]
pub(super) fn Answers() -> impl IntoView {
    view! {
        <section class="rx-light relative overflow-hidden border-y border-black/10 bg-[#f7f7f8] pb-24 pt-24 text-[#121214] sm:pb-32 sm:pt-28 xl:pb-40" aria-labelledby="answers-title">
            <div class="relative z-10 mx-auto max-w-[96rem] px-5 sm:px-8 lg:px-12">
                <p class="mb-5 text-center font-[var(--font-mono)] text-[0.68rem] uppercase tracking-[0.16em] text-[#746f76]">
                    "Illustrative profiles · generated portraits and fictional companies"
                </p>
                <h2 id="answers-title" class="mx-auto max-w-5xl text-center font-[var(--font-sans)] text-[clamp(2.25rem,4vw,4.4rem)] font-normal leading-[1.05] tracking-[-0.04em] text-[#353137]">
                    <span>"What developers ask about "</span>
                    <span class="inline-block font-[var(--font-display)] font-black uppercase tracking-[-0.055em] text-[#121214]">
                        "RYO"
                        <span class="text-[#b07a4a]">"KAI"</span>
                    </span>
                </h2>
            </div>

            <div class="relative z-10 mx-auto mt-20 max-w-[96rem] px-5 sm:mt-24 sm:px-8 lg:px-12 xl:mt-16" data-answer-wall>
                <div class="grid grid-cols-1 items-start gap-4 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 xl:gap-5">
                    {ANSWER_COLUMNS.into_iter().enumerate().map(|(column_index, answer_indexes)| {
                        view! {
                            <div
                                class=format!("flex min-w-0 flex-col gap-4 2xl:gap-5 {}", COLUMN_OFFSETS[column_index])
                                data-answer-column
                            >
                                {answer_indexes.iter().copied().map(|answer_index| {
                                    answer_card(ANSWERS[answer_index], PROFILES[answer_index])
                                }).collect_view()}
                            </div>
                        }
                    }).collect_view()}
                </div>
            </div>
        </section>
    }
}
