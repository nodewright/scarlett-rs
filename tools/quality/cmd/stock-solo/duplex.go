package main

func observeStock(sys, asound, port, duplexRate string) (*stockObservation, error) {
	return checkStock(sys, asound, port)
}
