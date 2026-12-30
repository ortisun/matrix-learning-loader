# System Programming in C

A greenhouse sensor sends the line `17,23` and waits for an `OK`. The course follows that line until a collector can answer it honestly: from the bytes in memory to a file, between processes and threads, over a network, and through crashes, repeated requests and impostors.

**Start with [Start here: reading a C program](lessons/m1-00-start-r2.en-US.json)** or [Comece aqui: ler um programa em C](lessons/m1-00-start-r2.pt-BR.json). The course has 22 lessons in each language. The material is original. Both editions use the same programs and expected results. In Matrix, use the course outline inside a lesson to follow the sequence below.

## Lesson guide

Each lesson says what it is about, presents a case from the greenhouse and the reason for choosing it, and builds the program that explains it. The first lesson introduces the project: the sensors, the collector that stores their readings, and the panel that shows them. Predict what a program will print before running it, then change one condition and predict again. When the result differs from the prediction, look for the earliest operation that could explain it.

| Lesson | Question to take into it | Evidence to produce afterwards |
|---|---|---|
| [Start here: reading a C program](lessons/m1-00-start-r2.en-US.json) | Why does a panel show a reading nobody sent? | Find the cell a function received as a copy. |
| [From measurement to bytes in C](lessons/m1-01-machine-r2.en-US.json) | Where does an integer become characters? | Show the bytes of a line, including the LF. |
| [From a rule in C to a program: building and testing](lessons/m1-02-build-r2.en-US.json) | How can a corrected header leave the old limit in use? | Change the limit and find the file that was not rebuilt. |
| [Libraries: copied, shared and opened at run time](lessons/m1-03-libraries-r2.en-US.json) | Which copy of a library does a program use, and when is it chosen? | Replace a library under a program that is already built. |
| [Descriptors and partial writes](lessons/m1-04-descriptors-r2.en-US.json) | How much did a short write store? | Finish a line that the kernel accepted in parts. |
| [Paths, permissions and names for the same file](lessons/m1-05-paths-r2.en-US.json) | Which file does an open descriptor follow after a rename? | Compare the inode before and after a replacement. |
| [Signals: stopping the collector without spoiling a line](lessons/m2-01-signals-r2.en-US.json) | Can a stop request arrive between the check and the sleep? | Stop a collector without cutting a line. |
| [Processes and pipes: creating a child and reading its result](lessons/m2-02-processes-r2.en-US.json) | Who still holds the write end of the pipe? | Name the process that keeps a reader waiting. |
| [Threads: mutex and condition variable](lessons/m2-03-threads-r2.en-US.json) | Where does an update disappear? | Defend the condition in the `while` around the wait. |
| [Semaphores: a queue with a fixed number of places](lessons/m2-04-semaphores-r2.en-US.json) | Which places are free, and which are full? | Account for every permission when the program stops. |
| [Communication between processes: FIFO, UNIX socket and shared memory](lessons/m2-05-ipc-r2.en-US.json) | What happens to a lock when its owner dies? | Choose a channel and say what it loses. |
| [Addresses and ports: a collector that answers over the network](lessons/m3-01-enderecos-r2.en-US.json) | Which of the machine’s addresses is the collector on? | Explain a connection that is refused. |
| [UDP: one reading per datagram](lessons/m3-02-datagramas-r2.en-US.json) | Where do readings go when nobody receives them? | Tell a lost reading from a repeated one. |
| [TCP: separating lines in a stream of bytes](lessons/m3-03-fluxo-r2.en-US.json) | Why do the same lines arrive cut in different places? | Recover the same lines from any size of read. |
| [poll, epoll and deadlines: serving many sensors at once](lessons/m3-04-prazos-r2.en-US.json) | How long may one slow sensor hold up the others? | Set a deadline that new bytes do not push back. |
| [Socket options: measuring and reducing the TCP delay](lessons/m3-05-opcoes-r2.en-US.json) | Where do the extra 40 ms come from? | Measure before and after changing one option. |
| [Binary format: from struct to message](lessons/m4-01-wire-r2.en-US.json) | What does another machine read in these four bytes? | Refuse a length the message cannot have. |
| [Retries: sending again without counting twice](lessons/m4-02-retries-r2.en-US.json) | Was a reading without an answer stored? | Repeat a request without counting it twice. |
| [Integrity and authorship: CRC, HMAC and signature](lessons/m4-03-integrity-r2.en-US.json) | Which errors get past the check? | Tell accidental damage from a forged tag. |
| [TLS: certificates, names and an encrypted channel](lessons/m4-04-tls-r2.en-US.json) | Who sent that `OK`? | Refuse a wrong name, an unknown authority and an expired certificate. |
| [Testing crashes: what OK promises](lessons/m4-05-review-r2.en-US.json) | What does `OK` promise after a crash? | Kill the service at every step and compare answers with rows. |
| [The complete collector](lessons/m4-06-collector-r2.en-US.json) | Do the parts still keep their promises together? | Run the final collector through crashes, bad clients and damaged files. |

The first eleven lessons form one sequence, from reading a program to choosing a channel between processes. The next five cover networks, and the last six cover reliable services.

### Books

The course selects its topics from Jin-Jwei Chen’s [System Programming Vol I](https://www.tenlong.com.tw/products/9781736193006) (2020, ISBN 9781736193006) and [System Programming Vol II](https://www.tenlong.com.tw/products/9781736193013) (2020, ISBN 9781736193013), using the public contents of the translated [first](https://www.tenlong.com.tw/products/9786263240773) and [second](https://www.tenlong.com.tw/products/9786263241114) volumes. The lessons do not follow the books chapter by chapter and can be read without them. As companion reading, Volume I goes with the first eleven lessons and Volume II with the rest. The full books were unavailable for a page-by-page comparison.

## Working environment

Every program and exercise is in C, on Linux. The lessons are written for Debian 12 with Bash, GCC and GNU Make. These packages cover what they use beyond that:

| Used for | Needed |
|---|---|
| Watching a program | `strace`, `gdb`, `valgrind` |
| Watching sockets | `ss`, `tcpdump`, `nc` |
| Stored requests and the release review | SQLite 3 with its headers (`-lsqlite3`) |
| Integrity, TLS and the final collector | OpenSSL 3.0 with its headers (`-lssl -lcrypto`) and the `openssl` command |

The first lesson shows how to open a Debian 12 container with all of these packages, for a reader on macOS or another system.

Use a separate disposable directory for each lesson. The network examples use only the loopback interface, and no external service or real credential is needed. `tcpdump` needs root or an equivalent capability, and `strace` needs permission to trace processes, which some containers remove.

The TLS lessons create their own certificate authority. Keep its keys out of version control and discard them afterwards. Timings and socket buffer sizes vary between machines, so compare their proportions with the lesson.

Each lesson cites the documentation behind its decisions. The greenhouse, numeric limits, retry policy and failure scenarios are course designs.

## Practice and acceptance

Each of the four competencies has at least 60 true/false items with feedback, and a deck of 60 cards. The opening lesson and the final collector reuse that practice. Each volume ends with a 20-item, 30-minute review. Timing is a study suggestion. There is no certification or official pass mark.

Every lesson also ends with exercises on a new case, with the solution folded under the question. For a practical review, save the code, the exact commands and a short explanation of one failed prediction, so that someone else can reproduce each check.

The final collector is accepted when these checks pass:

| Check | Accept when | If it fails |
|---|---|---|
| Crash at every step | Each of the nine stops ends with three `OK`s and three records. | Look for an answer that leaves before `fdatasync`. |
| Repeated reading | The same number and value get `OK` and add no record. A different value gets `CONFLICT`. | Print the last number read from the journal at the start. |
| Skipped number | The answer is `GAP` with the expected number, and nothing is stored. | Compare the number received with the last one stored. |
| Line without an end | It is refused at 21 bytes, and none of its bytes become a reading. | Check whether reading resumed before the LF. |
| Identity | Sensor 17 is accepted, and the certificate of 18 is refused for a line of 17. | If both are refused, check the common setup first. |
| Slow client | It is dropped after its deadline while another sensor gets its answer. | Check that new bytes do not restart the deadline. |
| Damaged journal | An unfinished last record is cut. A changed record prevents the start. | Compare the CRC of the first record reported. |
| Replacement | 900 readings survive three restarts, with 900 different numbers. | Compare the `OK`s of the sensor with the records. |

## Local catalog

The package is registered in [the development launcher](../../../../infrastructure/dev/README.md). Its program ID is `system-programming` and its curriculum version is `1.0`. The [prerequisite graph](prerequisites/1.0-r1.json) lets the reader work on local concurrency and networking independently after learning file operations. The final module uses both.

The local seed makes drafts visible for development. Independent editorial approval is pending. For imports outside development, follow the [review and publication guide](../../../../docs/content-authoring/import.md).
