import sys
p=sys.argv[1]; s=open(p,encoding='utf-8').read()
a='''                if (s == WOULD_BLOCK) {
                    if (getenv("INPUT_TEST_DEBUG")) {
                        fprintf(stderr, "woke r=%d revents=%x, nothing to consume\n", r,
                                p.revents);
                    }
                    break;
                }'''
b='''                if (s == WOULD_BLOCK) break;'''
assert a in s; s=s.replace(a,b)
a='''        if (p.revents & (POLLHUP | POLLERR)) {
            // The peer is gone; consume() reports DEAD_OBJECT next time.
            continue;
        }'''
b='''        if (p.revents & (POLLHUP | POLLERR)) {
            // The dispatcher closed the channel, and everything it sent has
            // been consumed: what the framework's NativeInputEventReceiver
            // does on ALOOPER_EVENT_HANGUP (dispose the receiver).
            printf("CLOSED\n");
            fflush(stdout);
            return 0;
        }'''
assert a in s; s=s.replace(a,b)
s=s.replace(" * Consumes events until the channel closes and prints"," * Consumes events until the channel hangs up and prints")
open(p,'w',encoding='utf-8',newline='\n').write(s)
